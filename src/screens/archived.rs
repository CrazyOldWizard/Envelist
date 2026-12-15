//! Archived route: read-only rows, restore and delete on hover.
//! Archiving is derived from `done`; this screen only filters by it.

use chrono::Local;
use egui::{Rect, Ui};

use crate::app::EnvelistApp;
use crate::components::entry_row::{self, RowActions, RowSpec};
use crate::components::icon::Icon;
use crate::route::Route;
use crate::screens::{chrome, empty_state};
use crate::time_fmt;

struct ArchivedRow {
    id: String,
    text: String,
    meta: String,
    tag: Option<crate::model::Tag>,
}

impl EnvelistApp {
    pub(crate) fn screen_archived(&mut self, ui: &mut Ui, content: Rect) {
        let now = Local::now();
        let total = self.archived_count();

        chrome::topbar(
            ui,
            content,
            Route::Archived.title(),
            &self.archived_summary(),
            &format!("{} to search", crate::platform::shortcut("K")),
        );
        self.search_row(ui, content);
        chrome::divider(ui, content, content.top() + 136.0);

        let rows = self.archived_rows(now);
        let area = chrome::list_rect(content, 153.0);
        self.hovered_row = None;

        if rows.is_empty() {
            if total == 0 {
                empty_state::empty_state(
                    ui,
                    area,
                    Icon::Archive,
                    "Nothing archived yet",
                    "Entries you tick off land here, so the open list stays short.",
                );
            } else {
                empty_state::empty_state(
                    ui,
                    area,
                    Icon::Archive,
                    "No matches",
                    "No archived entries match this search.",
                );
            }
        } else {
            let confirming = self.confirming.clone();
            let mut editing = self.editing.take();
            let mut hovered = None;
            let mut restore = None;
            let mut start = None;
            let mut copy_request = None;
            let mut ask_delete = None;
            let mut confirmed = None;
            let mut tag_change = None;
            let mut cancelled = false;
            let mut saved = false;
            let mut abandoned = false;

            chrome::list(ui, area, "archived-list", |ui| {
                for row in &rows {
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
                            &row.text,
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
                            ("archived", row.id.as_str()),
                            RowSpec {
                                text: &row.text,
                                meta: &row.meta,
                                checkbox: false,
                                done: true,
                                hover_fill: true,
                                alternate: false,
                                actions: RowActions {
                                    edit: true,
                                    copy: true,
                                    delete: true,
                                    restore: true,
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
                        if outcome.restore {
                            restore = Some(row.id.clone());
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
            if let Some(id) = restore {
                self.store.untick(&id);
            }
        }

        if self.editing.is_some() {
            self.text_focused = true;
        }

        let hint = if self.copied_recently() {
            "Copied to clipboard".to_owned()
        } else {
            format!(
                "{} restore · {} delete permanently · double-click to edit",
                crate::platform::shortcut("Shift+R"),
                crate::platform::DELETE
            )
        };
        chrome::bottom_hint(ui, content, &hint, self.store.last_error());
    }

    fn archived_rows(&self, now: chrono::DateTime<Local>) -> Vec<ArchivedRow> {
        let query = self.archived_query.trim().to_lowercase();
        let mut archived: Vec<_> = self
            .store
            .entries()
            .iter()
            .filter(|entry| entry.is_archived())
            .collect();
        archived.sort_by_key(|entry| std::cmp::Reverse(entry.done_at));

        archived
            .into_iter()
            .filter(|entry| query.is_empty() || entry.text.to_lowercase().contains(&query))
            .map(|entry| ArchivedRow {
                id: entry.id.clone(),
                text: entry.text.clone(),
                meta: entry
                    .done_at
                    .map(|done_at| time_fmt::done_meta(done_at, now, self.settings.clock))
                    .unwrap_or_default(),
                tag: entry.tag,
            })
            .collect()
    }
}
