//! The SRE agent's "In progress" tag (owner decision 2026-12-17): the whole agent is disabled in
//! this release, and each of its entry points carries this outlined grey tag (`.badge.wip` in
//! the mock) and does nothing. `Api::sre_in_progress` is the switch.

#![expect(clippy::float_arithmetic, reason = "layout in points (rule A8)")]

use crate::theme::{Palette, Theme};
use egui::{Align2, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
pub(crate) use kubecortex_core::sre::IN_PROGRESS_WORDS;

/// The tag's word.
pub(crate) const TAG: &str = "In progress";

const FONT: f32 = 11.0;
const PAD_X: f32 = 6.0;
const HEIGHT: f32 = 17.0;

/// Paints the tag with its right edge at `right_center`; returns where it went.
pub(crate) fn paint(painter: &Painter, p: &Palette, right_center: Pos2) -> Rect {
    let galley = painter.layout_no_wrap(TAG.to_owned(), FontId::proportional(FONT), p.ink_3);
    let size = Vec2::new(galley.size().x + 2.0 * PAD_X, HEIGHT);
    let rect = Rect::from_min_size(
        Pos2::new(right_center.x - size.x, right_center.y - size.y / 2.0),
        size,
    );
    painter.rect_stroke(rect, 9, Stroke::new(1.0, p.line), StrokeKind::Inside);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        TAG,
        FontId::proportional(FONT),
        p.ink_3,
    );
    rect
}

/// Paints the tag 6 points in from `right`, centred on `y` (a nav row's right end).
pub(crate) fn paint_at(painter: &Painter, p: &Palette, right: f32, y: f32) -> Rect {
    paint(painter, p, Pos2::new(right - 6.0, y))
}

/// The tag as a widget in the flow, with the reason on hover.
pub(crate) fn tag(ui: &mut Ui, theme: &Theme) -> Response {
    let p = &theme.palette;
    let width = ui
        .painter()
        .layout_no_wrap(TAG.to_owned(), FontId::proportional(FONT), p.ink_3)
        .size()
        .x
        + 2.0 * PAD_X;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    paint(ui.painter(), p, rect.right_center());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, TAG));
    response.on_hover_text(IN_PROGRESS_WORDS)
}
