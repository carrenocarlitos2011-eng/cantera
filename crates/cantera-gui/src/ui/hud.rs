use crate::i18n::Locale;
use crate::theme::Palette;
use crate::thumbs::Thumbs;
use cantera_world::BlockId;
use eframe::egui;
use glam::IVec3;

#[derive(Default)]
pub struct CursorHud {
    last: Option<(IVec3, BlockId)>,
}

impl CursorHud {
    pub fn show(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        sample: Option<(IVec3, BlockId)>,
        thumbs: &mut Thumbs,
        locale: Locale,
        pal: &Palette,
    ) {
        let ctx = ui.ctx();
        let id = egui::Id::unique("cursor_hud");
        let opacity = ctx.animate_bool_with_time(id, sample.is_some(), 0.14);
        self.last = sample.or(self.last);
        let Some((pos, block)) = self.last.filter(|_| opacity > 0.0 && rect.width() >= 100.0)
        else {
            return;
        };
        let key = block.name();
        let lang = locale.ui_lang();
        let catalog = cantera_core::catalog::active();
        let names = catalog.names();
        let label = names.display_block(&key, lang);
        let chips = names.state_chips(&key, lang);
        thumbs.begin_frame(ctx);
        let thumb = thumbs.get(ctx, &key);
        egui::Area::new(id)
            .order(egui::Order::Middle)
            .fixed_pos(rect.right_bottom() - egui::vec2(12.0, 12.0))
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_opacity(opacity);
                egui::Frame::new()
                    .fill(pal.card_elevated)
                    .stroke((1.0, pal.border))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_max_width((rect.width() - 40.0).min(300.0));
                        ui.horizontal_top(|ui| {
                            let (r, _) = ui
                                .allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 4, pal.bg_sunken);
                            if let Some(thumb) = thumb {
                                ui.painter().image(
                                    thumb.id(),
                                    r,
                                    egui::Rect::from_min_max(
                                        egui::Pos2::ZERO,
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );
                            }
                            ui.vertical(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(label).strong().color(pal.text),
                                    )
                                    .truncate(),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "X {}   Y {}   Z {}",
                                        pos.x, pos.y, pos.z
                                    ))
                                    .monospace()
                                    .small()
                                    .color(pal.text_weak),
                                );
                                if !chips.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        for chip in &chips {
                                            crate::ui_kit::chip(
                                                ui,
                                                None,
                                                &chip.label,
                                                pal.widget,
                                                pal.text,
                                            );
                                        }
                                    });
                                }
                            });
                        });
                    });
            });
    }
}
