//! Actionable notifications with a hover-paused lifetime.

use crate::{i18n::Strings, theme::Palette, ui_kit};
use eframe::egui;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

pub const DEFAULT_TTL: Duration = Duration::from_secs(4);
pub const MAX_VISIBLE: usize = 4;
const SLIDE_SECONDS: f64 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastAction {
    OpenFile(PathBuf),
    RevealInFolder(PathBuf),
    UndoLastEdit,
}

struct Toast {
    id: u64,
    message: String,
    severity: Severity,
    remaining: f64,
    action: Option<ToastAction>,
    hovered: bool,
    shown_since: Option<f64>,
    last_tick: Option<f64>,
}

#[derive(Default)]
pub struct ToastQueue {
    queue: VecDeque<Toast>,
    next_id: u64,
}

impl ToastQueue {
    pub fn push(
        &mut self,
        severity: Severity,
        message: impl Into<String>,
        action: Option<ToastAction>,
    ) {
        self.push_with_ttl(severity, message, action, DEFAULT_TTL);
    }

    pub fn push_with_ttl(
        &mut self,
        severity: Severity,
        message: impl Into<String>,
        action: Option<ToastAction>,
        ttl: Duration,
    ) {
        if ttl.is_zero() {
            return;
        }
        self.queue.push_back(Toast {
            id: self.next_id,
            message: message.into(),
            severity,
            remaining: ttl.as_secs_f64(),
            action,
            hovered: false,
            shown_since: None,
            last_tick: None,
        });
        self.next_id += 1;
    }

    pub fn visible_count(&self) -> usize {
        self.queue.len().min(MAX_VISIBLE)
    }

    fn tick(&mut self, now: f64) {
        for toast in self.queue.iter_mut().take(MAX_VISIBLE) {
            if let Some(last_tick) = toast.last_tick.replace(now) {
                if !toast.hovered {
                    toast.remaining -= (now - last_tick).max(0.0);
                }
            }
        }
        self.queue.retain(|toast| toast.remaining > 0.0);
        for toast in self.queue.iter_mut().take(MAX_VISIBLE) {
            toast.shown_since.get_or_insert(now);
            toast.last_tick.get_or_insert(now);
        }
    }

    /// Render the stack and return the action selected this frame.
    pub fn show(&mut self, ctx: &egui::Context, s: &Strings, pal: &Palette) -> Option<ToastAction> {
        use egui_phosphor::regular as icon;
        let now = ctx.input(|input| input.time);
        self.tick(now);
        if self.queue.is_empty() {
            return None;
        }
        let mut closed = Vec::new();
        let mut selected = None;
        let mut animating = false;
        egui::Area::new(egui::Id::unique("toast_queue"))
            .anchor(egui::Align2::RIGHT_TOP, [-12.0, 44.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                for toast in self.queue.iter_mut().take(MAX_VISIBLE) {
                    ui.push_id(toast.id, |ui| {
                        let elapsed = now - toast.shown_since.unwrap_or(now);
                        let slide = (1.0 - elapsed / SLIDE_SECONDS).clamp(0.0, 1.0);
                        animating |= slide > 0.0;
                        ui.add_space(12.0 * slide as f32);
                        let (glyph, label, color) = match toast.severity {
                            Severity::Info => (icon::INFO, s.toast_info, pal.text_weak),
                            Severity::Success => (icon::CHECK_CIRCLE, s.toast_success, pal.accent),
                            Severity::Warning => (icon::WARNING, s.toast_warning, pal.warning),
                            Severity::Error => (icon::X_CIRCLE, s.toast_error, pal.danger),
                        };
                        let card = egui::Frame::new()
                            .fill(pal.card_elevated)
                            .stroke(egui::Stroke::new(1.0, pal.border))
                            .corner_radius(8)
                            .inner_margin(10)
                            .show(ui, |ui| {
                                ui.set_max_width(
                                    (ctx.content_rect().width() - 48.0).clamp(1.0, 280.0),
                                );
                                ui.horizontal(|ui| {
                                    ui.label(ui_kit::icon(glyph).color(color))
                                        .on_hover_text(label);
                                    ui.strong(label);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button(ui_kit::icon(icon::X))
                                                .on_hover_text(s.dismiss)
                                                .clicked()
                                            {
                                                closed.push(toast.id);
                                            }
                                        },
                                    );
                                });
                                ui.label(&toast.message);
                                if let Some(action) = &toast.action {
                                    let label = match action {
                                        ToastAction::OpenFile(_) => s.toast_open_file,
                                        ToastAction::RevealInFolder(_) => s.toast_reveal_in_folder,
                                        ToastAction::UndoLastEdit => s.undo,
                                    };
                                    if ui.button(label).clicked() {
                                        selected = toast.action.take();
                                        closed.push(toast.id);
                                    }
                                }
                            });
                        toast.hovered = card.response.contains_pointer();
                    });
                }
            });
        self.queue.retain(|toast| !closed.contains(&toast.id));
        if animating || !closed.is_empty() {
            ctx.request_repaint();
        } else if let Some(seconds) = self
            .queue
            .iter()
            .take(MAX_VISIBLE)
            .filter(|toast| !toast.hovered)
            .map(|toast| toast.remaining)
            .min_by(f64::total_cmp)
        {
            ctx.request_repaint_after(Duration::from_secs_f64(seconds));
        }
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_queue_expires_respects_hover_pause_and_caps_visible_to_4() {
        let mut queue = ToastQueue::default();
        for index in 0..5 {
            queue.push(Severity::Info, index.to_string(), None);
        }
        queue.tick(0.0);
        assert_eq!(queue.visible_count(), 4);
        assert_eq!(queue.queue[4].shown_since, None);
        queue.tick(1.0);
        queue.queue[0].hovered = true;
        queue.tick(5.0);
        assert_eq!(queue.visible_count(), 2);
        assert_eq!(queue.queue[0].id, 0);
        assert_eq!(queue.queue[0].remaining, 3.0);
        assert_eq!(queue.queue[1].id, 4);
        assert_eq!(queue.queue[1].remaining, DEFAULT_TTL.as_secs_f64());
        queue.queue[0].hovered = false;
        queue.tick(8.0);
        assert_eq!(queue.visible_count(), 1);
        assert_eq!(queue.queue[0].id, 4);
        queue.tick(9.0);
        assert_eq!(queue.visible_count(), 0);
    }
}
