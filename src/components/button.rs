//! Button component: Style (Primary · Secondary · Input · Ghost) × State
//! (Default · Hover · Disabled). Hover is derived from the pointer, disabled
//! from the API.

use std::hash::Hash;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Rect, Response, Sense, Stroke, StrokeKind, Ui,
};

use crate::text::{self, Spec};
use crate::theme::{self, space};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    /// A secondary action on a form surface. Its resting fill matches an
    /// editable field, so it stays visible beside inputs on cards.
    Input,
    Ghost,
}

impl ButtonStyle {
    pub fn pad_x(self) -> f32 {
        match self {
            ButtonStyle::Primary | ButtonStyle::Secondary | ButtonStyle::Input => space::S16,
            ButtonStyle::Ghost => space::S12,
        }
    }
}

/// Width a hugging button needs for `label` in this style.
pub fn hugging_width(ui: &Ui, label: &str, style: ButtonStyle) -> f32 {
    let spec = Spec::new(
        theme::semibold(theme::label()),
        theme::label().line,
        theme::p().text,
    );
    (text::width(ui.painter(), &spec, label) + style.pad_x() * 2.0).max(theme::MIN_TARGET)
}

fn palette(style: ButtonStyle, enabled: bool, hovered: bool) -> (Color32, Stroke, Color32) {
    let (fill, stroke, label) = match style {
        ButtonStyle::Primary => (theme::p().primary, Stroke::NONE, theme::p().on_primary),
        ButtonStyle::Secondary => (
            Color32::TRANSPARENT,
            theme::hairline(theme::p().border),
            theme::p().text,
        ),
        ButtonStyle::Input => (
            theme::p().input,
            theme::hairline(theme::p().border),
            theme::p().text,
        ),
        ButtonStyle::Ghost => (Color32::TRANSPARENT, Stroke::NONE, theme::p().text_muted),
    };
    if !enabled {
        return match style {
            ButtonStyle::Primary => (theme::p().surface, Stroke::NONE, theme::p().text_subtle),
            ButtonStyle::Secondary => (
                Color32::TRANSPARENT,
                theme::hairline(theme::p().border),
                theme::p().text_subtle,
            ),
            ButtonStyle::Input => (
                theme::p().input,
                theme::hairline(theme::p().border),
                theme::p().text_subtle,
            ),
            ButtonStyle::Ghost => (Color32::TRANSPARENT, Stroke::NONE, theme::p().text_subtle),
        };
    }
    if hovered {
        return match style {
            ButtonStyle::Primary => (
                theme::p().primary_hover,
                Stroke::NONE,
                theme::p().on_primary,
            ),
            ButtonStyle::Secondary => (
                theme::p().hover,
                theme::hairline(theme::p().border),
                theme::p().text,
            ),
            ButtonStyle::Input => (
                theme::p().hover,
                theme::hairline(theme::p().border),
                theme::p().text,
            ),
            ButtonStyle::Ghost => (theme::p().hover, Stroke::NONE, theme::p().text),
        };
    }
    (fill, stroke, label)
}

/// Paints `label` centered in `rect` and returns the interaction response. The
/// hit area is grown to the 44 px minimum target without moving the artwork.
pub fn button(
    ui: &Ui,
    id_salt: impl Hash + std::fmt::Debug,
    rect: Rect,
    label: &str,
    style: ButtonStyle,
    enabled: bool,
) -> Response {
    let hit = Rect::from_center_size(
        rect.center(),
        egui::vec2(
            rect.width().max(theme::MIN_TARGET),
            rect.height().max(theme::MIN_TARGET),
        ),
    );
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(hit, ui.scope_id().with(id_salt), sense);
    let hovered = enabled && response.hovered();
    let (fill, stroke, label_color) = palette(style, enabled, hovered);

    let painter = ui.painter();
    let radius = CornerRadius::same(theme::radius::MD);
    if fill != Color32::TRANSPARENT || stroke != Stroke::NONE {
        painter.rect(rect, radius, fill, stroke, StrokeKind::Inside);
    }
    if response.has_focus() && enabled {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(theme::FOCUS_STROKE, theme::p().focus),
            StrokeKind::Outside,
        );
    }
    let spec = Spec::new(
        theme::semibold(theme::label()),
        theme::label().line,
        label_color,
    );
    text::draw(painter, rect, Align2::CENTER_CENTER, &spec, label);

    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_buttons_match_the_input_fill() {
        let (fill, _, _) = palette(ButtonStyle::Input, true, false);
        assert_eq!(fill, theme::p().input);

        let (disabled_fill, _, _) = palette(ButtonStyle::Input, false, false);
        assert_eq!(disabled_fill, theme::p().input);

        let (hovered_fill, _, _) = palette(ButtonStyle::Input, true, true);
        assert_eq!(hovered_fill, theme::p().hover);
    }
}
