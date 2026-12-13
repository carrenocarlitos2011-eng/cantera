//! Desktop front end for cantera: preview, edit and export a model's blocks.

// No console window behind the app on Windows; failures show in a dialog.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use cantera_gui::app::CanteraApp;
use eframe::{egui, egui_wgpu};
use std::process::ExitCode;
use std::sync::Arc;

/// A measurement run (`CANTERA_FPS`) needs uncapped frames, or every mean
/// reads the monitor's refresh rate.
fn wgpu_options() -> egui_wgpu::WgpuConfiguration {
    let mut options = egui_wgpu::WgpuConfiguration::default();
    if std::env::var_os("CANTERA_FPS").is_some() {
        options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    }
    options
}

/// The logo in black and orange, drawn once at startup.
fn window_icon() -> egui::IconData {
    const SIZE: u32 = 256;
    egui::IconData {
        rgba: cantera_gui::logo::rasterize(SIZE, [0x16, 0x13, 0x0f, 255], [0xd9, 0x77, 0x42, 255]),
        width: SIZE,
        height: SIZE,
    }
}

fn main() -> ExitCode {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        depth_buffer: 24,
        wgpu_options: wgpu_options(),
        viewport: egui::ViewportBuilder::default()
            .with_title("cantera")
            .with_inner_size([1280.0, 800.0])
            .with_maximized(true)
            .with_drag_and_drop(true)
            .with_icon(Arc::new(window_icon())),
        ..Default::default()
    };
    let result = eframe::run_native(
        "cantera",
        options,
        Box::new(|cc| Ok(Box::new(CanteraApp::new(cc)))),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let text = cantera_gui::startup::error_text(&e);
            eprintln!("{text}");
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("cantera")
                .set_description(text)
                .show();
            ExitCode::FAILURE
        }
    }
}
