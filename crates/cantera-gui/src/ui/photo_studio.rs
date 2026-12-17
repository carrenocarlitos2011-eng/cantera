//! Live framing and full-resolution image capture.

use crate::app::CanteraApp;
use crate::i18n::Strings;
use crate::jobs::{Job, PictureTarget};
use crate::panels::render_dialog::{RenderDialog, ViewPick};
use crate::view::render::AtmospherePreset;
use cantera_render::{Image, Options, Side};
use cantera_world::IBox;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, Stroke, Vec2};
use std::time::{Duration, Instant};

const PREVIEW_SIDE: u32 = 320;
const PREVIEW_DELAY: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum AspectPreset {
    Wide,
    Square,
    Portrait,
    UltraHd,
    #[default]
    Free,
}

impl AspectPreset {
    const ALL: [Self; 5] = [
        Self::Wide,
        Self::Square,
        Self::Portrait,
        Self::UltraHd,
        Self::Free,
    ];

    fn dimensions(self, free: [u32; 2]) -> [u32; 2] {
        match self {
            Self::Wide => [1920, 1080],
            Self::Square => [1440, 1440],
            Self::Portrait => [1080, 1920],
            Self::UltraHd => [3840, 2160],
            Self::Free => free,
        }
    }
}

#[derive(PartialEq)]
struct Framing {
    revision: u64,
    options: Options,
    slice_y: Option<i32>,
}

impl Framing {
    fn preview_options(&self) -> Options {
        let Options { width, height, .. } = self.options;
        let long = width.max(height);
        let scaled = |side: u32| ((side * PREVIEW_SIDE + long / 2) / long).max(1);
        Options {
            width: scaled(width),
            height: scaled(height),
            framing_aspect: Some(width as f32 / height as f32),
            ssaa: 1,
            ..self.options.clone()
        }
    }
}

#[derive(Default)]
enum ClipboardStatus {
    #[default]
    Idle,
    Copied,
    Failed(String),
}

#[derive(Default)]
pub(crate) struct PhotoStudio {
    aspect: AspectPreset,
    framing: Option<Framing>,
    preview_due: Option<Instant>,
    preview_gen: Option<u64>,
    preview_texture: Option<egui::TextureHandle>,
    preview_error: Option<String>,
    copy_gen: Option<u64>,
    clipboard_status: ClipboardStatus,
}

impl PhotoStudio {
    fn clear_preview(&mut self) {
        self.framing = None;
        self.preview_due = None;
        self.preview_gen = None;
        self.preview_texture = None;
        self.preview_error = None;
    }

    pub(crate) fn is_preview(&self, gen: u64) -> bool {
        self.preview_gen == Some(gen)
    }

    pub(crate) fn is_copy(&self, gen: u64) -> bool {
        self.copy_gen == Some(gen)
    }

    pub(crate) fn accept_preview(&mut self, ctx: &egui::Context, result: Result<Image, String>) {
        self.preview_gen = None;
        match result {
            Ok(image) => {
                self.preview_texture = Some(ctx.load_texture(
                    "photo_studio_preview",
                    ColorImage::from_rgba_unmultiplied(
                        [image.width as usize, image.height as usize],
                        &image.rgba,
                    ),
                    egui::TextureOptions::LINEAR,
                ));
            }
            Err(error) => {
                self.preview_texture = None;
                self.preview_error = Some(error);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Capture {
    Save,
    Copy,
}

impl CanteraApp {
    pub(crate) fn render_window(&mut self, ctx: &egui::Context) {
        if !self.picture.open || self.project.world.is_none() {
            self.photo_studio.clear_preview();
            self.picture.open = false;
            return;
        }

        let s = self.locale.strings();
        let mut open = true;
        let mut capture = None;
        let has_selection = self.selection.is_some();
        let has_report = self.check.current_report(self.project.revision).is_some();
        if !has_report {
            self.picture.highlight = false;
        }
        let viewport_atmosphere = self.atmosphere;
        egui::Window::new(s.photo_studio)
            .id(egui::Id::unique("photo_studio"))
            .open(&mut open)
            .collapsible(false)
            .default_width(420.0)
            .vscroll(true)
            .show(ctx, |ui| {
                view_controls(ui, s, &mut self.picture);
                ui.horizontal_wrapped(|ui| {
                    for (preset, label) in AspectPreset::ALL.into_iter().zip(s.photo_aspects) {
                        ui.selectable_value(&mut self.photo_studio.aspect, preset, label);
                    }
                });
                let size = self.photo_studio.aspect.dimensions(self.picture.size);
                ui.horizontal(|ui| {
                    ui.label(s.picture_size);
                    if self.photo_studio.aspect == AspectPreset::Free {
                        ui.add(egui::DragValue::new(&mut self.picture.size[0]).range(16..=8192));
                        ui.label("×");
                        ui.add(egui::DragValue::new(&mut self.picture.size[1]).range(16..=8192));
                    } else {
                        ui.label(format!("{} × {}", size[0], size[1]));
                    }
                });
                atmosphere_control(ui, s, &mut self.picture.atmosphere, viewport_atmosphere);
                ui.checkbox(&mut self.picture.transparent, s.photo_transparent);
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.picture.grid, s.picture_grid);
                    ui.add_enabled(
                        has_report,
                        egui::Checkbox::new(&mut self.picture.highlight, s.picture_highlight),
                    );
                    ui.add_enabled(
                        has_selection,
                        egui::Checkbox::new(&mut self.picture.use_selection, s.only_selection),
                    );
                });
                self.refresh_photo_preview(ctx);
                preview_frame(
                    ui,
                    s,
                    &self.photo_studio,
                    self.photo_studio.aspect.dimensions(self.picture.size),
                    self.picture.transparent,
                );
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!self.rendering, egui::Button::new(s.photo_save_png))
                        .clicked()
                    {
                        capture = Some(Capture::Save);
                    }
                    if ui
                        .add_enabled(!self.rendering, egui::Button::new(s.photo_copy))
                        .clicked()
                    {
                        capture = Some(Capture::Copy);
                    }
                    if self.rendering {
                        ui.spinner();
                    }
                });
                match &self.photo_studio.clipboard_status {
                    ClipboardStatus::Idle => {}
                    ClipboardStatus::Copied => {
                        ui.label(s.photo_copied);
                    }
                    ClipboardStatus::Failed(error) => {
                        ui.label(s.photo_copy_error).on_hover_text(error);
                    }
                }
            });
        self.picture.open = open;
        if let Some(capture) = capture {
            self.capture_photo(capture);
        }
        if !open {
            self.photo_studio.clear_preview();
            self.photo_studio.clipboard_status = ClipboardStatus::Idle;
        }
    }

    fn photo_framing(&self) -> Framing {
        let region = self
            .selection
            .filter(|_| self.picture.use_selection)
            .map(|sel| IBox::new(sel.min(), sel.max()));
        let (mut options, slice_y) = self.picture.capture_options(
            &self.camera,
            region,
            self.check.current_report(self.project.revision),
            self.atmosphere,
        );
        [options.width, options.height] = self
            .photo_studio
            .aspect
            .dimensions([options.width, options.height]);
        Framing {
            revision: self.project.revision,
            options,
            slice_y,
        }
    }

    fn refresh_photo_preview(&mut self, ctx: &egui::Context) {
        let framing = self.photo_framing();
        let studio = &mut self.photo_studio;
        let now = Instant::now();
        if studio.framing.as_ref() != Some(&framing) {
            let keep_texture = studio.framing.as_ref().is_some_and(|previous| {
                let a = &previous.options;
                let b = &framing.options;
                previous.revision == framing.revision
                    && a.width * b.height == b.width * a.height
                    && (a.background[3] == 0) == (b.background[3] == 0)
            });
            if !keep_texture {
                studio.preview_texture = None;
            }
            studio.preview_gen = None;
            studio.preview_error = None;
            studio.framing = Some(framing);
            studio.preview_due = Some(now + PREVIEW_DELAY);
        }
        if let Some(due) = studio.preview_due {
            if now < due {
                ctx.request_repaint_after(due - now);
                return;
            }
            studio.preview_due = None;
            if let (Some(framing), Some(world)) = (&studio.framing, &self.project.world) {
                studio.preview_gen = Some(self.worker.submit(Job::Render {
                    world: world.clone(),
                    opts: framing.preview_options(),
                    slice_y: framing.slice_y,
                    target: PictureTarget::Preview {
                        revision: framing.revision,
                    },
                }));
            }
        }
    }

    fn capture_photo(&mut self, capture: Capture) {
        let Some(world) = self.project.world.clone() else {
            return;
        };
        let Framing {
            options: opts,
            slice_y,
            ..
        } = self.photo_framing();
        let target = match capture {
            Capture::Save => {
                let mut dialog = rfd::FileDialog::new()
                    .add_filter(self.locale.strings().photo_png_filter, &["png"])
                    .set_file_name(format!("{}.png", self.project_stem()));
                if let Some(dir) = &self.last_dir {
                    dialog = dialog.set_directory(dir);
                }
                let Some(path) = dialog.save_file() else {
                    return;
                };
                self.remember_dir(&path);
                PictureTarget::Save(path)
            }
            Capture::Copy => PictureTarget::Clipboard,
        };
        self.photo_studio.clipboard_status = ClipboardStatus::Idle;
        self.render_gen = self.worker.submit(Job::Render {
            world,
            opts,
            slice_y,
            target,
        });
        self.photo_studio.copy_gen = matches!(capture, Capture::Copy).then_some(self.render_gen);
        self.rendering = true;
        self.status_note = None;
    }

    pub(crate) fn finish_photo_copy(&mut self, result: Result<(), String>) {
        self.rendering = false;
        self.photo_studio.copy_gen = None;
        let s = self.locale.strings();
        match result {
            Ok(()) => {
                self.status_note = Some(s.photo_copied.into());
                self.photo_studio.clipboard_status = ClipboardStatus::Copied;
            }
            Err(error) => {
                self.status_note = Some(s.photo_copy_error.into());
                self.photo_studio.clipboard_status = ClipboardStatus::Failed(error);
            }
        }
    }
}

fn view_controls(ui: &mut egui::Ui, s: &Strings, dialog: &mut RenderDialog) {
    ui.horizontal_wrapped(|ui| {
        for (view, label) in [
            (ViewPick::Iso, s.view_iso),
            (ViewPick::Top, s.view_top),
            (ViewPick::Side, s.view_side),
            (ViewPick::Slice, s.slice),
            (ViewPick::Camera, s.view_camera),
        ] {
            ui.selectable_value(&mut dialog.view, view, label);
        }
    });
    match dialog.view {
        ViewPick::Iso => ui.horizontal(|ui| {
            for (corner, label) in (0..4).zip(s.photo_corners) {
                ui.selectable_value(&mut dialog.corner, corner, label);
            }
        }),
        ViewPick::Side => ui.horizontal(|ui| {
            for (side, label) in [Side::North, Side::South, Side::East, Side::West]
                .into_iter()
                .zip(s.photo_sides)
            {
                ui.selectable_value(&mut dialog.side, side, label);
            }
        }),
        ViewPick::Slice => ui.horizontal(|ui| {
            ui.label(s.photo_layer);
            ui.add(egui::DragValue::new(&mut dialog.slice_y));
        }),
        ViewPick::Top | ViewPick::Camera => return,
    };
}

fn atmosphere_control(
    ui: &mut egui::Ui,
    s: &Strings,
    chosen: &mut Option<AtmospherePreset>,
    viewport: AtmospherePreset,
) {
    let label = |preset| s.photo_atmospheres[preset as usize];
    ui.horizontal_wrapped(|ui| {
        ui.label(s.photo_lighting);
        let selected = match *chosen {
            Some(preset) => label(preset).to_owned(),
            None => format!("{} · {}", s.photo_viewport_lighting, label(viewport)),
        };
        egui::ComboBox::from_id_salt("photo_atmosphere")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                ui.selectable_value(chosen, None, s.photo_viewport_lighting);
                for preset in AtmospherePreset::ALL {
                    ui.selectable_value(chosen, Some(preset), label(preset));
                }
            });
    });
}

fn preview_frame(
    ui: &mut egui::Ui,
    s: &Strings,
    studio: &PhotoStudio,
    [width, height]: [u32; 2],
    transparent: bool,
) {
    let stage_size = Vec2::new(ui.available_width().clamp(1.0, 420.0), 220.0);
    let (stage, response) = ui.allocate_exact_size(stage_size, egui::Sense::hover());
    let painter = ui.painter_at(stage);
    painter.rect_filled(stage, 4.0, ui.visuals().extreme_bg_color);

    let aspect = width.max(1) as f32 / height.max(1) as f32;
    let height = (stage.height() - 12.0).min((stage.width() - 12.0).max(1.0) / aspect);
    let frame = Rect::from_center_size(stage.center(), Vec2::new(height * aspect, height));
    if transparent {
        let check = painter.with_clip_rect(frame.intersect(stage));
        let colors = [
            ui.visuals().faint_bg_color,
            ui.visuals().widgets.inactive.bg_fill,
        ];
        let tile = 12.0;
        for y in 0..(frame.height() / tile).ceil() as usize {
            for x in 0..(frame.width() / tile).ceil() as usize {
                let pos = frame.min + Vec2::new(x as f32, y as f32) * tile;
                check.rect_filled(
                    Rect::from_min_size(pos, Vec2::splat(tile)),
                    0.0,
                    colors[(x + y) % 2],
                );
            }
        }
    }
    if let Some(texture) = &studio.preview_texture {
        painter.image(
            texture.id(),
            frame,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    let guide = Stroke::new(1.0, Color32::from_white_alpha(110));
    for t in [1.0 / 3.0, 2.0 / 3.0] {
        let x = frame.left() + t * frame.width();
        let y = frame.top() + t * frame.height();
        painter.vline(x, frame.y_range(), guide);
        painter.hline(frame.x_range(), y, guide);
    }
    painter.rect_stroke(frame, 0.0, guide, egui::StrokeKind::Inside);
    if let Some(error) = &studio.preview_error {
        response.on_hover_text(error);
        ui.weak(s.photo_preview_error);
    } else if studio.preview_due.is_some() || studio.preview_gen.is_some() {
        ui.weak(s.photo_preview_pending);
    }
}

#[cfg(test)]
mod tests {
    use super::{AspectPreset, Framing, Options, PREVIEW_SIDE};

    #[test]
    fn aspect_presets_compute_expected_dimensions() {
        let custom = [1234, 567];
        for (preset, expected) in [
            (AspectPreset::Wide, [1920, 1080]),
            (AspectPreset::Square, [1440, 1440]),
            (AspectPreset::Portrait, [1080, 1920]),
            (AspectPreset::UltraHd, [3840, 2160]),
            (AspectPreset::Free, custom),
        ] {
            assert_eq!(preset.dimensions(custom), expected);
            let [width, height] = expected;
            let framing = Framing {
                revision: 1,
                options: Options {
                    width,
                    height,
                    ..Options::default()
                },
                slice_y: None,
            };
            let preview = framing.preview_options();
            assert_eq!(preview.width.max(preview.height), PREVIEW_SIDE);
            assert_eq!(preview.framing_aspect, Some(width as f32 / height as f32));
        }
    }
}
