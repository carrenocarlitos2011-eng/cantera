//! What the app remembers between runs, and where Minecraft's jars are.

use crate::i18n::Locale;
use crate::theme::{AccentPreset, Density, ThemeMode};
use crate::workspaces::{PanelLayout, WorkspacePreset};
use cantera_core::textures::jar_version;
use cantera_core::version::{self, McVersion};
use cantera_core::{GridParams, ModelParams};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const STORAGE_KEY: &str = "cantera-settings";
/// A jar is usable for textures when it has the game's block assets.
const PROBE: &str = "assets/minecraft/blockstates/stone.json";

fn default_ui_scale() -> f32 {
    1.0
}

fn default_swatch_size() -> f32 {
    22.0
}

fn default_console_font_size() -> f32 {
    12.5
}

pub const MAX_RECENT_PROJECTS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: PathBuf,
    pub kind_badge: String,
    pub dims: [u32; 3],
    pub blocks: u64,
    pub saved_epoch_secs: u64,
    pub thumb_png: Option<PathBuf>,
}

pub fn push_recent_project(list: &mut Vec<RecentProject>, entry: RecentProject) {
    list.retain(|r| r.path != entry.path);
    list.insert(0, entry);
    list.truncate(MAX_RECENT_PROJECTS);
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolbarSize {
    Small28,
    #[default]
    Medium36,
    Large44,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolbarDock {
    #[default]
    LeftVertical,
    TopHorizontal,
    BottomCenterDock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolbarConfig {
    pub size: ToolbarSize,
    pub dock: ToolbarDock,
    pub show_labels: bool,
    pub show_shortcut_badges: bool,
}

impl Default for ToolbarConfig {
    fn default() -> Self {
        Self {
            size: ToolbarSize::Medium36,
            dock: ToolbarDock::LeftVertical,
            show_labels: false,
            show_shortcut_badges: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialViewMode {
    #[default]
    List,
    Grid,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuantityUnit {
    #[default]
    Blocks,
    Stacks64,
    Shulkers1728,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Client jars for textures (and for "Generate from my jars…").
    pub jars: Vec<PathBuf>,
    /// Resource packs; later ones win.
    pub packs: Vec<PathBuf>,
    pub colors: Option<PathBuf>,
    pub last_dir: Option<PathBuf>,
    pub model: ModelParams,
    pub grid: GridParams,
    pub first_run_done: bool,
    /// Optional explicit Python interpreter for running cantera scripts.
    pub python: Option<PathBuf>,
    /// UI language (`En` or `Es`).
    pub locale: Locale,
    /// Dark or light look.
    pub theme: ThemeMode,
    /// Accent color preset.
    pub accent: AccentPreset,
    /// Floating card opacity (`0.88..=0.96`).
    #[serde(default = "default_card_opacity")]
    pub card_opacity: f32,
    /// Global UI scale (`0.80..=1.50`).
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    /// Spacing density profile.
    pub density: Density,
    /// Active workspace preset.
    pub workspace: WorkspacePreset,
    /// Persistent panel open/closed state and widths.
    pub layout: PanelLayout,
    /// Starred block IDs in the unified block catalog.
    pub favorite_blocks: Vec<String>,
    /// Recently used block IDs (LRU capped at 16).
    pub recent_blocks: Vec<String>,
    /// Materials panel / catalog display mode.
    pub material_view_mode: MaterialViewMode,
    /// Thumbnail size in Materials & Catalog (`20.0..=72.0`).
    #[serde(default = "default_swatch_size")]
    pub swatch_size: f32,
    /// Quantity unit in Materials (Blocks / Stacks / Shulkers).
    pub quantity_unit: QuantityUnit,
    /// Configurable floating/docked tool rail.
    pub toolbar: ToolbarConfig,
    /// Python console font size (`11.0..=20.0`).
    #[serde(default = "default_console_font_size")]
    pub console_font_size: f32,
    /// Whether the Python console is docked in the bottom panel.
    pub docked_console: bool,
    /// Recently opened/saved projects (max 12).
    pub recent_projects: Vec<RecentProject>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            jars: Vec::new(),
            packs: Vec::new(),
            colors: None,
            last_dir: None,
            model: ModelParams::default(),
            grid: GridParams::default(),
            first_run_done: false,
            python: None,
            locale: Locale::default(),
            theme: ThemeMode::default(),
            accent: AccentPreset::default(),
            card_opacity: default_card_opacity(),
            ui_scale: default_ui_scale(),
            density: Density::default(),
            workspace: WorkspacePreset::default(),
            layout: PanelLayout::default(),
            favorite_blocks: Vec::new(),
            recent_blocks: Vec::new(),
            material_view_mode: MaterialViewMode::default(),
            swatch_size: default_swatch_size(),
            quantity_unit: QuantityUnit::default(),
            toolbar: ToolbarConfig::default(),
            console_font_size: default_console_font_size(),
            docked_console: false,
            recent_projects: Vec::new(),
        }
    }
}

fn default_card_opacity() -> f32 {
    0.93
}

/// Remembers what was last written, so settings are saved as soon as they
/// change (not only on a clean exit).
#[derive(Default)]
pub struct Autosave {
    last: Option<Settings>,
}

impl Autosave {
    /// `true` when `now` differs from what was last saved; it then counts as
    /// saved.
    pub fn changed(&mut self, now: &Settings) -> bool {
        if self.last.as_ref() == Some(now) {
            return false;
        }
        self.last = Some(now.clone());
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JarCandidate {
    pub path: PathBuf,
    pub usable: bool,
}

/// Existing Minecraft folders: Windows (`%APPDATA%`), macOS and Linux.
pub fn minecraft_dirs(appdata: Option<&Path>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let candidates = [
        appdata.map(|a| a.join(".minecraft")),
        home.map(|h| h.join("Library/Application Support/minecraft")),
        home.map(|h| h.join(".minecraft")),
    ];
    for dir in candidates.into_iter().flatten() {
        if dir.is_dir() && !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

/// The current user's Minecraft folders.
pub fn default_minecraft_dirs() -> Vec<PathBuf> {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    minecraft_dirs(appdata.as_deref(), home.as_deref())
}

fn has_assets(jar: &Path) -> bool {
    let Ok(file) = std::fs::File::open(jar) else {
        return false;
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return false;
    };
    let found = zip.by_name(PROBE).is_ok();
    found
}

/// `versions/<v>/<v>.jar` under a Minecraft folder, newest name first.
pub fn find_jars(mc_dir: &Path) -> Vec<JarCandidate> {
    let Ok(entries) = std::fs::read_dir(mc_dir.join("versions")) else {
        return Vec::new();
    };
    let mut out: Vec<JarCandidate> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let jar = e.path().join(format!("{}.jar", name.to_string_lossy()));
            jar.is_file().then(|| JarCandidate {
                usable: has_assets(&jar),
                path: jar,
            })
        })
        .collect();
    out.sort_by(|a, b| b.path.cmp(&a.path));
    out
}

/// The version folder of the launcher profile used most recently, from
/// `launcher_profiles.json` (`lastVersionId` of the newest `lastUsed`).
pub fn last_played(mc_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(mc_dir.join("launcher_profiles.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    json.get("profiles")?
        .as_object()?
        .values()
        .filter_map(|p| {
            // Timestamps come in several ISO forms; the first 19 characters
            // (date and time) compare correctly as text.
            let used = p.get("lastUsed")?.as_str()?;
            let id = p.get("lastVersionId")?.as_str()?;
            let used: String = used.chars().take(19).collect();
            mc_dir
                .join("versions")
                .join(id)
                .is_dir()
                .then(|| (used, id.to_string()))
        })
        .max()
        .map(|(_, id)| id)
}

/// Jars of `mc_dir` with the last played version first (then newest name
/// first, as [`find_jars`]).
pub fn find_jars_last_played_first(mc_dir: &Path) -> Vec<JarCandidate> {
    let mut jars = find_jars(mc_dir);
    if let Some(id) = last_played(mc_dir) {
        let jar = mc_dir.join("versions").join(&id).join(format!("{id}.jar"));
        if let Some(i) = jars.iter().position(|c| c.path == jar) {
            let c = jars.remove(i);
            jars.insert(0, c);
        }
    }
    jars
}

/// The version to export for by default: the first configured jar's game
/// version (see [`version::for_data_version`]). `None` without a readable
/// jar, or for a game older than every known version.
pub fn game_version(jars: &[PathBuf]) -> Option<&'static McVersion> {
    let (_, world) = jar_version(jars.first()?).ok()?;
    version::for_data_version(world)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::fake_jar;
    use std::fs;

    #[test]
    fn detects_existing_minecraft_dirs_only() {
        let appdata = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        assert!(minecraft_dirs(Some(appdata.path()), Some(home.path())).is_empty());
        fs::create_dir(appdata.path().join(".minecraft")).unwrap();
        fs::create_dir(home.path().join(".minecraft")).unwrap();
        assert_eq!(
            minecraft_dirs(Some(appdata.path()), Some(home.path())),
            [
                appdata.path().join(".minecraft"),
                home.path().join(".minecraft")
            ]
        );
        assert_eq!(
            minecraft_dirs(None, Some(home.path())),
            [home.path().join(".minecraft")]
        );
    }

    #[test]
    fn finds_version_jars() {
        let mc = tempfile::tempdir().unwrap();
        let versions = mc.path().join("versions");
        for v in ["1.20.1", "1.21.4"] {
            fs::create_dir_all(versions.join(v)).unwrap();
            let jar = fake_jar(&versions.join(v));
            fs::rename(jar, versions.join(v).join(format!("{v}.jar"))).unwrap();
        }
        fs::create_dir_all(versions.join("broken")).unwrap();
        fs::write(versions.join("stray.txt"), "x").unwrap();
        let found = find_jars(mc.path());
        let paths: Vec<_> = found.iter().map(|c| c.path.clone()).collect();
        assert_eq!(
            paths,
            [
                versions.join("1.21.4").join("1.21.4.jar"),
                versions.join("1.20.1").join("1.20.1.jar")
            ]
        );
        assert!(found.iter().all(|c| c.usable));
        assert!(find_jars(&mc.path().join("missing")).is_empty());
    }

    #[test]
    fn marks_jars_without_assets_unusable() {
        let mc = tempfile::tempdir().unwrap();
        let dir = mc.path().join("versions").join("fabric");
        fs::create_dir_all(&dir).unwrap();
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("version.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, b"{}").unwrap();
        fs::write(dir.join("fabric.jar"), zip.finish().unwrap().into_inner()).unwrap();
        let found = find_jars(mc.path());
        assert_eq!(found.len(), 1);
        assert!(!found[0].usable);
    }

    #[test]
    fn last_played_profile_jar_comes_first() {
        let mc = tempfile::tempdir().unwrap();
        let versions = mc.path().join("versions");
        for v in ["1.20.1", "1.21.4", "fabric-1.21.11"] {
            fs::create_dir_all(versions.join(v)).unwrap();
            let jar = fake_jar(&versions.join(v));
            fs::rename(jar, versions.join(v).join(format!("{v}.jar"))).unwrap();
        }
        assert_eq!(last_played(mc.path()), None, "no profiles file");
        fs::write(
            mc.path().join("launcher_profiles.json"),
            r#"{"profiles":{
                "a":{"lastUsed":"2026-11-27T12:53:51-0600","lastVersionId":"1.21.4"},
                "b":{"lastUsed":"2026-12-11T03:38:12.165Z","lastVersionId":"1.20.1"},
                "c":{"lastUsed":"2027-01-01T00:00:00.000Z","lastVersionId":"gone"},
                "d":{"lastUsed":"1970-01-02T00:00:00.000Z","lastVersionId":"latest-release"}}}"#,
        )
        .unwrap();
        assert_eq!(last_played(mc.path()).as_deref(), Some("1.20.1"));
        let order: Vec<_> = find_jars_last_played_first(mc.path())
            .into_iter()
            .map(|c| c.path)
            .collect();
        assert_eq!(
            order,
            [
                versions.join("1.20.1").join("1.20.1.jar"),
                versions.join("fabric-1.21.11").join("fabric-1.21.11.jar"),
                versions.join("1.21.4").join("1.21.4.jar"),
            ]
        );
    }

    #[test]
    fn game_version_comes_from_the_first_jar() {
        let dir = tempfile::tempdir().unwrap();
        let jar = fake_jar(dir.path());
        assert_eq!(
            game_version(std::slice::from_ref(&jar)).unwrap().name,
            "1.21.4"
        );
        assert!(game_version(&[]).is_none());
        assert!(game_version(&[dir.path().join("nope.jar"), jar]).is_none());
    }

    #[test]
    fn autosave_reports_each_change_once() {
        let mut a = Autosave::default();
        let mut s = Settings::default();
        assert!(a.changed(&s), "first look saves");
        assert!(!a.changed(&s));
        s.first_run_done = true;
        assert!(a.changed(&s));
        assert!(!a.changed(&s));
    }

    #[test]
    fn settings_roundtrip_json() {
        let mut s = Settings {
            jars: vec!["a.jar".into()],
            packs: vec!["p.zip".into()],
            first_run_done: true,
            theme: ThemeMode::Light,
            ..Settings::default()
        };
        s.grid.fill = cantera_core::FillMode::Solid;
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn old_settings_without_theme_load_dark() {
        let s: Settings = serde_json::from_str(r#"{"locale":"Es","first_run_done":true}"#).unwrap();
        assert_eq!(s.theme, ThemeMode::Dark);
        assert_eq!(s.locale, Locale::Es);
        assert!(s.first_run_done);
    }

    #[test]
    fn old_settings_default_to_normal_density_and_unit_scale() {
        let s: Settings = serde_json::from_str(r#"{"locale":"En"}"#).unwrap();
        assert_eq!(s.ui_scale, 1.0);
        assert_eq!(s.density, Density::Normal);
        assert_eq!(s.workspace, WorkspacePreset::Conversion3D);
        assert!(s.layout.left_open && s.layout.right_open && !s.layout.bottom_open);
    }

    #[test]
    fn recent_projects_dedup_by_path_and_cap_at_12() {
        let mut list = Vec::new();
        for i in 0..15 {
            push_recent_project(
                &mut list,
                RecentProject {
                    path: PathBuf::from(format!("p{i}.cantera")),
                    kind_badge: "CANTERA".into(),
                    dims: [10, 20, 30],
                    blocks: 100,
                    saved_epoch_secs: i,
                    thumb_png: None,
                },
            );
        }
        assert_eq!(list.len(), 12);
        assert_eq!(list[0].path, PathBuf::from("p14.cantera"));
        push_recent_project(
            &mut list,
            RecentProject {
                path: PathBuf::from("p5.cantera"),
                kind_badge: "CANTERA".into(),
                dims: [10, 20, 30],
                blocks: 200,
                saved_epoch_secs: 99,
                thumb_png: None,
            },
        );
        assert_eq!(list.len(), 12);
        assert_eq!(list[0].path, PathBuf::from("p5.cantera"));
        assert_eq!(list[0].blocks, 200);
    }
}
