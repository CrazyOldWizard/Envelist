//! Todo route: open todos plus the ticked row that lingers for the tick delay.

use chrono::{DateTime, Local, Utc};
use egui::{Rect, Ui};

use crate::app::EnvelistApp;
use crate::components::entry_row::{self, RowActions, RowSpec};
use crate::components::icon::Icon;
use crate::route::Route;
use crate::screens::{chrome, empty_state};
use crate::time_fmt;

struct TodoRow {
    id: String,
    text: String,
    meta: String,
    done: bool,
    tag: Option<crate::model::Tag>,
}

impl EnvelistApp {
    pub(crate) fn screen_todo(&mut self, ui: &mut Ui, content: Rect) {
        let now = Utc::now();
        chrome::topbar(
            ui,
            content,
            Route::Todo.title(),
            &self.todo_summary(now),
            &format!("{} search", crate::platform::shortcut("K")),
        );
        let composer = self.composer_row(ui, content, Route::Todo);
        let divider_y = content.top() + 84.0 + composer.height + 16.0;
        chrome::divider(ui, content, divider_y);

        let rows = self.todo_rows(now);
        let area = chrome::list_rect(content, divider_y - content.top() + 17.0);
        self.hovered_row = None;

        if rows.is_empty() {
            empty_state::empty_state(
                ui,
                area,
                Icon::Todo,
                "Nothing to do",
                "Add your first entry above. Enter saves it and opens the next line.",
            );
        } else {
            let confirming = self.confirming.clone();
            let alternate_rows = self.settings.alternate_rows;
            let mut editing = self.editing.take();
            let mut hovered = None;
            let mut ticked = None;
            let mut start = None;
            let mut copy_request = None;
            let mut ask_delete = None;
            let mut confirmed = None;
            let mut tag_change = None;
            let mut cancelled = false;
            let mut saved = false;
            let mut abandoned = false;

            chrome::list(ui, area, "todo-list", |ui| {
                for (index, row) in rows.iter().enumerate() {
                    if confirming.as_deref() == Some(row.id.as_str()) {
                        let outcome = entry_row::confirm_row(
                            ui,
                            ("confirm", row.id.as_str()),
                            "Delete this entry permanently?",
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
                            ("todo", row.id.as_str()),
                            RowSpec {
                                text: &row.text,
                                meta: &row.meta,
                                checkbox: true,
                                done: row.done,
                                hover_fill: !row.done,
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
                        if outcome.ticked && !row.done {
                            ticked = Some(row.id.clone());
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
            if let Some(id) = ticked {
                self.tick(&id);
            }
        }

        if self.editing.is_some() {
            self.text_focused = true;
        }

        let hint = if self.copied_recently() {
            "Copied to clipboard".to_owned()
        } else {
            format!(
                "Enter saves · {} undo tick · {} copies hovered · double-click to edit",
                crate::platform::shortcut("Z"),
                crate::platform::shortcut("C")
            )
        };
        chrome::bottom_hint(ui, content, &hint, self.store.last_error());
    }

    fn todo_rows(&self, now: DateTime<Utc>) -> Vec<TodoRow> {
        let lingering = self.tick_linger.as_ref().map(|linger| linger.id.as_str());
        self.store
            .entries()
            .iter()
            .filter(|entry| {
                entry.kind.is_todo() && (!entry.done || Some(entry.id.as_str()) == lingering)
            })
            .map(|entry| TodoRow {
                id: entry.id.clone(),
                text: entry.text.clone(),
                meta: if entry.done {
                    entry
                        .done_at
                        .map(|done_at| {
                            time_fmt::done_meta(
                                done_at,
                                now.with_timezone(&Local),
                                self.settings.clock,
                            )
                        })
                        .unwrap_or_else(|| time_fmt::age(entry.created_at, now))
                } else {
                    time_fmt::age(entry.created_at, now)
                },
                done: entry.done,
                tag: entry.tag,
            })
            .collect()
    }

    fn todo_summary(&self, now: DateTime<Utc>) -> String {
        let open = self
            .store
            .entries()
            .iter()
            .filter(|e| e.is_open_todo())
            .count();
        let today = now.with_timezone(&Local).date_naive();
        let done_today = self
            .store
            .entries()
            .iter()
            .filter_map(|entry| entry.done_at)
            .filter(|done_at| done_at.with_timezone(&Local).date_naive() == today)
            .count();
        format!("{open} open · {done_today} done today")
    }
}
