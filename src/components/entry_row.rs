//! Entry row component: State = Todo · Hover · Done · Note, plus inline edit
//! and inline delete confirmation. Rows grow when their text wraps.
//!
//! Hover is resolved from the pointer position rather than from the widget
//! response: the row's own action buttons sit on top of it, so showing a button
//! on hover used to steal the pointer, un-hover the row, and hide the button
//! again. That was the archived restore flicker.

use std::hash::Hash;
use std::sync::Arc;

use egui::{
    Align2, CornerRadius, Galley, Layout, Margin, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder,
    epaint::text::{LayoutJob, TextFormat, TextWrapping},
    pos2, vec2,
};

use crate::components::{button, checkbox, icon::Icon, input};
use crate::model::Tag;
use crate::text::{self, Spec};
use crate::theme::{self, space};

pub const ACTION_BOX: f32 = 32.0;
const ACTION_GAP: f32 = 4.0;
const PAD_X: f32 = space::S12;
const PAD_Y: f32 = space::S8;
const BOX: f32 = theme::CHECKBOX;
/// Hit area for the color dot at the start of every row.
const TAG_BOX: f32 = 24.0;
const TAG_GAP: f32 = 2.0;
const TAG_DOT: f32 = 5.5;

#[derive(Debug, Clone, Copy, Default)]
pub struct RowActions {
    pub edit: bool,
    pub copy: bool,
    pub delete: bool,
    pub restore: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Action {
    Restore,
    Edit,
    Copy,
    Delete,
}

impl RowActions {
    fn list(self) -> Vec<(Icon, Action)> {
        let mut actions = Vec::new();
        if self.restore {
            actions.push((Icon::Restore, Action::Restore));
        }
        if self.edit {
            actions.push((Icon::Edit, Action::Edit));
        }
        if self.copy {
            actions.push((Icon::Copy, Action::Copy));
        }
        if self.delete {
            actions.push((Icon::Delete, Action::Delete));
        }
        actions
    }

    /// Space always reserved on the right, hovered or not, so nothing shifts
    /// sideways when the icons appear.
    fn width(self) -> f32 {
        let count = self.list().len();
        if count == 0 {
            0.0
        } else {
            count as f32 * ACTION_BOX + (count as f32 - 1.0) * ACTION_GAP + PAD_X
        }
    }
}

pub struct RowSpec<'a> {
    pub text: &'a str,
    pub meta: &'a str,
    pub checkbox: bool,
    pub done: bool,
    pub hover_fill: bool,
    pub alternate: bool,
    pub actions: RowActions,
    pub tag: Option<Tag>,
}

#[derive(Debug, Default)]
pub struct RowOutcome {
    pub clicked: bool,
    pub double_clicked: bool,
    pub ticked: bool,
    pub edit: bool,
    pub copy: bool,
    pub delete: bool,
    pub restore: bool,
    pub tag_clicked: bool,
    pub hovered: bool,
}

fn tag_color(tag: Tag) -> egui::Color32 {
    let palette = theme::p();
    match tag {
        Tag::Red => palette.danger,
        Tag::Yellow => palette.warning,
        Tag::Green => palette.success,
        Tag::Blue => palette.info,
    }
}

fn text_spec(done: bool) -> Spec {
    let color = if done {
        theme::p().text_muted
    } else {
        theme::p().text
    };
    let spec = Spec::new(theme::regular(theme::body()), theme::body().line, color);
    if done { spec.strike() } else { spec }
}

fn meta_spec() -> Spec {
    Spec::new(
        theme::regular(theme::meta()),
        theme::meta().line,
        theme::p().text_subtle,
    )
}

/// Width available to the text column in a row of `width`.
pub fn text_width(ui: &Ui, width: f32, spec: &RowSpec<'_>) -> f32 {
    let meta = text::width(ui.painter(), &meta_spec(), spec.meta);
    let reserved =
        PAD_X + TAG_BOX + TAG_GAP + BOX + space::S12 + meta + space::S8 + spec.actions.width();
    (width - reserved).max(80.0)
}

/// Height a row needs for its text at the given width.
pub fn row_height(ui: &Ui, width: f32, spec: &RowSpec<'_>) -> f32 {
    let galley = text::layout(
        ui.painter(),
        &text_spec(spec.done),
        spec.text,
        text_width(ui, width, spec),
        usize::MAX,
    );
    (galley.size().y + PAD_Y * 2.0).max(theme::ROW_H)
}

/// Anchors the alternate fill at the bottom row so adding a new top row does
/// not change existing rows' colors.
pub fn alternate_from_bottom(index: usize, row_count: usize) -> bool {
    row_count.saturating_sub(index + 1) % 2 == 1
}

pub fn display_row(
    ui: &mut Ui,
    id_salt: impl Hash + std::fmt::Debug + Copy,
    spec: RowSpec<'_>,
) -> RowOutcome {
    let width = ui.available_width();
    let height = row_height(ui, width, &spec);
    let (rect, row) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let pointer_inside = ui.rect_contains_pointer(rect);

    let painter = ui.painter();
    let radius = CornerRadius::same(theme::radius::MD);
    if spec.alternate {
        painter.rect_filled(rect, radius, theme::p().row_alternate);
    }
    if spec.hover_fill && pointer_inside {
        painter.rect_filled(rect, radius, theme::p().hover);
    }

    let box_top = rect.top() + PAD_Y + (theme::body().line - BOX) / 2.0;
    let mut outcome = RowOutcome::default();

    let tag_center = pos2(rect.left() + PAD_X + TAG_BOX / 2.0, box_top + BOX / 2.0);
    let tag_hit = Rect::from_min_max(
        pos2(rect.left(), rect.top()),
        pos2(rect.left() + PAD_X + TAG_BOX, rect.bottom()),
    );
    let tag_response = ui.interact(
        tag_hit,
        ui.scope_id().with((id_salt, "tag")),
        Sense::click(),
    );
    if tag_response.hovered() {
        painter.circle_filled(tag_center, TAG_DOT + 4.0, theme::p().hover);
    }
    match spec.tag {
        Some(tag) => painter.circle_filled(tag_center, TAG_DOT, tag_color(tag)),
        None => painter.circle_stroke(
            tag_center,
            TAG_DOT,
            Stroke::new(theme::ICON_STROKE, theme::p().text_subtle),
        ),
    };
    outcome.tag_clicked = tag_response.clicked() && pointer_inside;
    tag_response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Cycle the color tag");

    if spec.checkbox {
        let box_rect = Rect::from_min_size(
            pos2(rect.left() + PAD_X + TAG_BOX + TAG_GAP, box_top),
            vec2(BOX, BOX),
        );
        let hit = Rect::from_min_max(
            pos2(rect.left() + PAD_X + TAG_BOX, rect.top()),
            pos2(
                rect.left() + PAD_X + TAG_BOX + theme::MIN_TARGET,
                rect.bottom(),
            ),
        );
        let response = checkbox::checkbox(ui, (id_salt, "checkbox"), box_rect, hit, spec.done);
        outcome.ticked = response.clicked() && pointer_inside;
    }

    let text_x = rect.left() + PAD_X + TAG_BOX + TAG_GAP + BOX + space::S12;
    let actions_w = spec.actions.width();
    let text_w = text_width(ui, width, &spec);
    let spec_text = text_spec(spec.done);
    let galley = text::layout(painter, &spec_text, spec.text, text_w, usize::MAX);
    painter.galley(pos2(text_x, rect.top() + PAD_Y), galley, spec_text.color);

    text::draw(
        painter,
        Rect::from_min_size(
            pos2(rect.right() - actions_w - 120.0, rect.top() + PAD_Y),
            vec2(120.0, theme::meta().line),
        ),
        Align2::RIGHT_TOP,
        &meta_spec(),
        spec.meta,
    );

    let actions = spec.actions.list();
    let count = actions.len();
    for (index, (icon, action)) in actions.into_iter().enumerate() {
        let offset = (count - index) as f32;
        let x = rect.right() - PAD_X - offset * ACTION_BOX - (offset - 1.0) * ACTION_GAP;
        let box_rect = Rect::from_min_size(
            pos2(x, rect.top() + (height - ACTION_BOX) / 2.0),
            vec2(ACTION_BOX, ACTION_BOX),
        );
        let response = ui.interact(
            box_rect,
            ui.scope_id().with((id_salt, action)),
            Sense::click(),
        );
        if pointer_inside || response.hovered() {
            if response.hovered() {
                painter.rect_filled(
                    box_rect,
                    CornerRadius::same(theme::radius::SM),
                    theme::p().selected,
                );
            }
            icon.paint(
                ui,
                Rect::from_center_size(box_rect.center(), vec2(theme::ICON, theme::ICON)),
                if response.hovered() {
                    theme::p().text
                } else {
                    theme::p().text_muted
                },
            );
        }
        if response.clicked() {
            match action {
                Action::Restore => outcome.restore = true,
                Action::Edit => outcome.edit = true,
                Action::Copy => outcome.copy = true,
                Action::Delete => outcome.delete = true,
            }
        }
    }

    let consumed = outcome.ticked
        || outcome.edit
        || outcome.copy
        || outcome.delete
        || outcome.restore
        || outcome.tag_clicked;
    outcome.clicked = row.clicked() && !consumed;
    outcome.double_clicked = row.double_clicked() && !consumed;
    outcome.hovered = pointer_inside;
    outcome
}

pub struct EditOutcome {
    pub submit: bool,
    pub cancel: bool,
    pub focused: bool,
}

fn edit_spec() -> Spec {
    Spec::new(
        theme::regular(theme::body()),
        theme::body().line,
        theme::p().text,
    )
}

fn edit_galley(ui: &Ui, text: &str, max_width: f32) -> Arc<Galley> {
    let spec = edit_spec();
    let format = TextFormat {
        font_id: spec.font,
        color: spec.color,
        line_height: Some(spec.line),
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.append(text, 0.0, format);
    job.keep_trailing_whitespace = true;
    job.wrap = TextWrapping {
        max_width,
        max_rows: usize::MAX,
        break_anywhere: false,
        overflow_character: None,
    };
    ui.painter().layout_job(job)
}

fn edit_row_size(ui: &Ui, width: f32, text: &str) -> (f32, usize) {
    let inner_width = (width - PAD_X * 2.0).max(0.0);
    let galley = edit_galley(ui, text, inner_width);
    let rows = galley.rows.len().max(1);
    let content_height = galley.size().y.max(theme::body().line);
    ((content_height + PAD_Y * 2.0).max(theme::ROW_H), rows)
}

/// Edits an entry in place. The row grows with wrapped text, explicit newlines
/// and the caret's trailing line. Enter submits, Esc cancels, clicking away
/// submits.
pub fn editing_row(
    ui: &mut Ui,
    id_salt: impl Hash + std::fmt::Debug,
    buffer: &mut String,
    request_focus: bool,
) -> EditOutcome {
    let width = ui.available_width();
    let (height, rows) = edit_row_size(ui, width, buffer);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());

    ui.painter().rect(
        rect,
        CornerRadius::same(theme::radius::MD),
        theme::p().input,
        Stroke::new(theme::FOCUS_STROKE, theme::p().focus),
        StrokeKind::Inside,
    );

    let inner = rect.shrink2(vec2(PAD_X, PAD_Y));
    let id = ui.scope_id().with(("edit", &id_salt));
    // Plain Enter saves without inserting a newline; Shift+Enter keeps the
    // newline and the row grows on the next frame.
    let entered = input::consume_plain_enter(ui, id);
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(inner)
            .layout(Layout::top_down(egui::Align::Min)),
    );
    let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
        edit_galley(ui, buf.as_str(), wrap_width)
    };
    let response = child.add(
        TextEdit::multiline(buffer)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .font(theme::regular(theme::body()))
            .text_color(theme::p().text)
            .desired_width(inner.width())
            .desired_rows(rows)
            .layouter(&mut layouter)
            .cursor_at_end(true),
    );
    let was_focused = response.has_focus();
    if request_focus {
        response.request_focus();
    }

    let (enter, escape) = ui.input(|i| {
        (
            entered || (i.key_pressed(egui::Key::Enter) && !i.modifiers.shift),
            i.key_pressed(egui::Key::Escape),
        )
    });

    EditOutcome {
        submit: enter && !escape,
        cancel: escape,
        focused: was_focused,
    }
}

pub struct ConfirmOutcome {
    pub delete: bool,
    pub cancel: bool,
}

/// Inline confirmation shown in place of a row. No modal dialog: the design set
/// has none, and keeping it in the row avoids a second window.
pub fn confirm_row(
    ui: &mut Ui,
    id_salt: impl Hash + std::fmt::Debug + Copy,
    prompt: &str,
) -> ConfirmOutcome {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::ROW_H), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(theme::radius::MD),
        theme::p().surface_raised,
    );

    let prompt_spec = Spec::new(
        theme::regular(theme::body()),
        theme::body().line,
        theme::p().text,
    );
    text::draw(
        painter,
        Rect::from_min_size(
            pos2(rect.left() + PAD_X, rect.top()),
            vec2((rect.width() - 220.0).max(60.0), rect.height()),
        ),
        Align2::LEFT_CENTER,
        &prompt_spec,
        prompt,
    );

    let delete_label = "Delete";
    let cancel_label = "Cancel";
    let delete_w = button::hugging_width(ui, delete_label, button::ButtonStyle::Secondary);
    let cancel_w = button::hugging_width(ui, cancel_label, button::ButtonStyle::Ghost);
    let delete_rect = Rect::from_min_size(
        pos2(
            rect.right() - PAD_X - delete_w,
            rect.center().y - theme::FIELD_H / 2.0,
        ),
        vec2(delete_w, theme::FIELD_H),
    );
    let cancel_rect = Rect::from_min_size(
        pos2(delete_rect.left() - space::S8 - cancel_w, delete_rect.top()),
        vec2(cancel_w, theme::FIELD_H),
    );

    let cancel = button::button(
        ui,
        (id_salt, "cancel"),
        cancel_rect,
        cancel_label,
        button::ButtonStyle::Ghost,
        true,
    )
    .clicked();
    let delete = button::button(
        ui,
        (id_salt, "delete"),
        delete_rect,
        delete_label,
        button::ButtonStyle::Secondary,
        true,
    )
    .clicked();

    ConfirmOutcome { delete, cancel }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    fn edit_size(width: f32, text: &str) -> (f32, usize) {
        let ctx = Context::default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            ..Default::default()
        };
        let mut size = (0.0, 0);
        let mut output = ctx.run_ui(input, |ui| {
            size = edit_row_size(ui, width, text);
        });
        output.textures_delta.clear();
        size
    }

    #[test]
    fn alternating_rows_anchor_at_the_bottom_and_survive_a_top_insert() {
        let before: Vec<_> = (0..5)
            .map(|index| alternate_from_bottom(index, 5))
            .collect();
        assert_eq!(before, vec![false, true, false, true, false]);

        let after: Vec<_> = (0..5)
            .map(|old_index| alternate_from_bottom(old_index + 1, 6))
            .collect();
        assert_eq!(before, after);
        assert!(alternate_from_bottom(0, 6));
    }

    #[test]
    fn edit_row_height_grows_for_wrapped_text_and_explicit_lines() {
        let short = edit_size(240.0, "short");
        let wrapped = edit_size(240.0, &"long wrapped text ".repeat(20));
        assert!(wrapped.0 > short.0);
        assert!(wrapped.1 > short.1);

        let explicit = edit_size(240.0, "one\ntwo\nthree");
        assert_eq!(explicit.1, 3);
        assert!(explicit.0 >= short.0 + theme::body().line * 2.0);

        let trailing = edit_size(240.0, "one\n");
        assert_eq!(trailing.1, 2);
        assert_eq!(edit_size(240.0, "").1, 1);

        let shortened = edit_size(240.0, "short again");
        assert!(shortened.0 < wrapped.0);
    }
}
