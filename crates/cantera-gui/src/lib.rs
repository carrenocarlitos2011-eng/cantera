//! Everything behind the cantera desktop app; `main.rs` only starts it.
//! Modules other than `app`, `ui`, `theme`, `toasts`, `ui_kit`, `thumbs` and `view::render`
//! hold no egui/wgpu code.

pub mod app;
pub mod command_palette;
pub mod frame_stats;
pub mod i18n;
pub mod jobs;
pub mod live;
pub mod logo;
pub mod panels;
pub mod project_file;
pub mod script;
pub mod settings;
pub mod startup;
pub mod state;
#[cfg(test)]
mod test_support;
pub mod theme;
pub mod thumbs;
pub mod toasts;
pub mod tools;
pub mod ui;
pub mod ui_kit;
pub mod view;
pub mod workspaces;
pub mod world_ops;
