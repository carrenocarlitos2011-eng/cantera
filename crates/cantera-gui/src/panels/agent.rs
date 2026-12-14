//! The *Agent* window: the link to an MCP agent, its guide, the hand edits
//! it will be told about, and a console that runs Python like `build` does.

use crate::i18n::Strings;
use crate::live::Live;
use std::path::PathBuf;

/// What an MCP client config needs to start the cantera server.
pub const MCP_CONFIG: &str = r#"{"command": "python", "args": ["-m", "cantera.mcp"]}"#;

/// The same text the `guide` tool gives an agent.
pub const GUIDE: &str = include_str!("../../../cantera-py/python/cantera/AGENTS.md");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    /// No server: `CANTERA_NO_LIVE`, or it failed to start.
    Off,
    Waiting,
    Connected,
}

pub fn link_state(live: Option<&Live>) -> LinkState {
    match live {
        None => LinkState::Off,
        Some(l) if l.client_connected() => LinkState::Connected,
        Some(_) => LinkState::Waiting,
    }
}

pub fn link_text(state: LinkState, s: &Strings) -> &'static str {
    match state {
        LinkState::Off => s.agent_off,
        LinkState::Waiting => s.agent_waiting,
        LinkState::Connected => s.agent_connected,
    }
}

/// The console's code as a script: a fresh world, the code, then show it.
pub fn console_source(code: &str) -> String {
    let mut out = String::from("import cantera as c; w = c.World()\n");
    out.push_str(code);
    if !code.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("w.save()\n");
    out
}

/// `~/.cantera/console/console.py`.
pub fn console_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(
        PathBuf::from(home)
            .join(".cantera")
            .join("console")
            .join("console.py"),
    )
}

#[derive(Default)]
pub struct AgentPanel {
    pub open: bool,
    pub guide_open: bool,
    pub code: String,
    /// Run from scratch: drop the hand edits made over the last run.
    pub reset: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;

    #[test]
    fn console_script_has_prelude_and_save() {
        let src = console_source("w.box((0,0,0),(1,1,1),\"stone\")");
        let lines: Vec<&str> = src.lines().collect();
        assert_eq!(lines[0], "import cantera as c; w = c.World()");
        assert_eq!(lines[1], "w.box((0,0,0),(1,1,1),\"stone\")");
        assert_eq!(lines.last(), Some(&"w.save()"));
        // A trailing newline in the code does not leave a blank line.
        assert_eq!(console_source("x = 1\n").lines().count(), 3);
    }

    #[test]
    fn live_status_text() {
        for locale in [Locale::En, Locale::Es] {
            let s = locale.strings();
            let texts = [LinkState::Off, LinkState::Waiting, LinkState::Connected]
                .map(|st| link_text(st, s));
            assert_eq!(texts, [s.agent_off, s.agent_waiting, s.agent_connected]);
            assert!(texts[0] != texts[1] && texts[1] != texts[2] && texts[0] != texts[2]);
        }
        assert_eq!(link_state(None), LinkState::Off);
        let dir = tempfile::tempdir().unwrap();
        let live = Live::start(
            std::sync::Arc::new(|| {}),
            Some(dir.path().join("live.json")),
        )
        .unwrap();
        assert_eq!(link_state(Some(&live)), LinkState::Waiting);
    }

    #[test]
    fn guide_is_the_agents_text() {
        assert!(GUIDE.contains("w.box("));
        let v: serde_json::Value = serde_json::from_str(MCP_CONFIG).unwrap();
        assert_eq!(v["args"][1], "cantera.mcp");
    }
}
