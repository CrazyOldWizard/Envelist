//! Notes route: plain text rows, no checkbox, relative-time meta.

use chrono::{DateTime, Utc};
use egui::{Rect, Ui};

use crate::app::EnvelistApp;
use crate::components::entry_row::{self, RowActions, RowSpec};
use crate::route::Route;
use crate::screens::chrome;
use crate::theme::space;
use crate::time_fmt;

struct NoteRow {
    id: String,
    text: String,
    meta: String,
    tag: Option<crate::model::Tag>,
}

impl EnvelistApp {
    pub(crate) fn screen_notes(&mut self, ui: &mut Ui, content: Rect) {
        let now = Utc::now();
        chrome::topbar(
            ui,
            content,
            Route::Notes.title(),
            &self.notes_summary(now),
            &format!("{} new note", crate::platform::shortcut("N")),
        );
        let composer = self.composer_row(ui, content, Route::Notes);
        let divider_y = content.top() + 84.0 + composer.height + space::S16;
        chrome::divider(ui, content, divider_y);

        let rows = self.note_rows(now);
        let area = chrome::list_rect(content, divider_y - content.top() + 17.0);

        // Notes have no designed empty state; the list simply stays empty.
        let confirming = self.confirming.clone();
        let alternate_rows = self.settings.alternate_rows;
        let mut editing = self.editing.take();
        let mut hovered = None;
        let mut start = None;
        let mut copy_request = None;
        let mut ask_delete = None;
        let mut confirmed = None;
        let mut tag_change = None;
        let mut cancelled = false;
        let mut saved = false;
        let mut abandoned = false;

        chrome::list(ui, area, "notes-list", |ui| {
            for (index, row) in rows.iter().enumerate() {
                if confirming.as_deref() == Some(row.id.as_str()) {
                    let outcome = entry_row::confirm_row(
                        ui,
                        ("confirm", row.id.as_str()),
                        "Delete this note permanently?",
                    );
                    if outcome.delete {
                        confirmed = Some(row.id.clone());
                    }
                    if outcome.cancel {
                        cancelled = true;
                    }
                } else if let Some(edit) = editing.as_mut().filter(|e| e.id == row.id) {
                    let focus = edit.focus;
                    edit.focus = false;
                    let outcome = entry_row::editing_row(
                        ui,
                        ("edit", row.id.as_str()),
                        &mut edit.buffer,
                        focus,
                    );
                    if outcome.cancel {
                        abandoned = true;
                    } else if outcome.submit || (!focus && !outcome.focused) {
                        saved = true;
                    }
                } else {
                    let outcome = entry_row::display_row(
                        ui,
                        ("note", row.id.as_str()),
                        RowSpec {
                            text: &row.text,
                            meta: &row.meta,
                            checkbox: false,
                            done: false,
                            hover_fill: false,
                            alternate: alternate_rows
                                && entry_row::alternate_from_bottom(index, rows.len()),
                            actions: RowActions {
                                edit: true,
                                copy: true,
                                delete: true,
                                restore: false,
                            },
                            tag: row.tag,
                        },
                    );
                    if outcome.tag_clicked {
                        tag_change = Some(row.id.clone());
                    }
                    if outcome.hovered {
                        hovered = Some(row.id.clone());
                    }
                    if outcome.edit || outcome.double_clicked {
                        start = Some((row.id.clone(), row.text.clone()));
                    }
                    if outcome.copy {
                        copy_request = Some(row.id.clone());
                    }
                    if outcome.delete {
                        ask_delete = Some(row.id.clone());
                    }
                }
            }
        });

        self.editing = editing;
        self.hovered_row = hovered;
        if let Some(id) = confirmed {
            self.delete_entry(&id);
        }
        if cancelled {
            self.confirming = None;
        }
        if let Some((id, text)) = start {
            self.start_edit(&id, &text);
        }
        if let Some(id) = copy_request {
            self.copy_entry(ui.ctx(), &id);
        }
        if let Some(id) = ask_delete {
            self.request_delete(&id);
        }
        if saved {
            self.save_edit();
        }
        if abandoned {
            self.cancel_edit();
        }
        if let Some(id) = tag_change {
            self.store.cycle_tag(&id);
        }

        if self.editing.is_some() {
            self.text_focused = true;
        }

        let hint = if self.copied_recently() {
            "Copied to clipboard".to_owned()
        } else {
            format!(
                "Enter saves · Shift+Enter new line · {} new note · double-click to edit",
                crate::platform::shortcut("N")
            )
        };
        chrome::bottom_hint(ui, content, &hint, self.store.last_error());
    }

    fn note_rows(&self, now: DateTime<Utc>) -> Vec<NoteRow> {
        self.store
            .entries()
            .iter()
            .filter(|entry| entry.kind == crate::model::Kind::Note)
            .map(|entry| NoteRow {
                id: entry.id.clone(),
                text: entry.text.clone(),
                meta: time_fmt::relative(entry.created_at, now),
                tag: entry.tag,
            })
            .collect()
    }

    fn notes_summary(&self, now: DateTime<Utc>) -> String {
        let notes: Vec<_> = self
            .store
            .entries()
            .iter()
            .filter(|entry| entry.kind == crate::model::Kind::Note)
            .collect();
        if let Some(latest) = notes.first() {
            format!(
                "{} notes · edited {}",
                notes.len(),
                time_fmt::relative(latest.created_at, now)
            )
        } else {
            "0 notes · saved".to_owned()
        }
    }
}
