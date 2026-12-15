//! Search across every entry. Reached with the search shortcut, closed with
//! Esc; Enter opens the first match and clicking a row opens that entry's list.

use chrono::{DateTime, Local, Utc};
use egui::{Key, Rect, Ui};

use crate::app::EnvelistApp;
use crate::components::entry_row::{self, RowActions, RowSpec};
use crate::components::icon::Icon;
use crate::components::input;
use crate::model::Entry;
use crate::route::Route;
use crate::screens::{chrome, empty_state};
use crate::theme;
use crate::time_fmt;

struct SearchRow {
    id: String,
    text: String,
    meta: String,
    done: bool,
    tag: Option<crate::model::Tag>,
    route: Route,
}

pub fn screen(app: &mut EnvelistApp, ui: &mut Ui, content: Rect) {
    let now = Utc::now();
    let rows = app.search_rows(now);
    let query = app.search_query.trim().to_owned();

    let summary = if query.is_empty() {
        "todos, notes and the archive".to_owned()
    } else {
        format!(
            "{} match{} for “{query}”",
            rows.len(),
            if rows.len() == 1 { "" } else { "es" }
        )
    };
    chrome::topbar(ui, content, "Search", &summary, "Esc closes");

    let field = Rect::from_min_size(
        egui::pos2(content.left() + theme::CONTENT_PAD_X, content.top() + 84.0),
        egui::vec2(content.width() - theme::CONTENT_PAD_X * 2.0, theme::FIELD_H),
    );
    let outcome = input::field(
        ui,
        "global-search",
        field,
        &mut app.search_query,
        "Search todos, notes and the archive…",
        app.focus_search_field,
    );
    app.focus_search_field = false;
    app.text_focused = outcome.focused;
    if outcome.escaped {
        app.show_search = false;
        return;
    }
    chrome::divider(ui, content, content.top() + 136.0);

    let area = chrome::list_rect(content, 153.0);
    if query.is_empty() {
        empty_state::empty_state(
            ui,
            area,
            Icon::Search,
            "Search everything",
            "Type to find a todo, a note, or something you archived. Enter opens the first match.",
        );
    } else if rows.is_empty() {
        empty_state::empty_state(
            ui,
            area,
            Icon::Search,
            "No matches",
            "Nothing here matches that search.",
        );
    } else {
        let mut open = None;
        let mut tag_change = None;
        chrome::list(ui, area, "search-list", |ui| {
            for row in &rows {
                let outcome = entry_row::display_row(
                    ui,
                    ("search", row.id.as_str()),
                    RowSpec {
                        text: &row.text,
                        meta: &row.meta,
                        checkbox: false,
                        done: row.done,
                        hover_fill: true,
                        alternate: false,
                        actions: RowActions::default(),
                        tag: row.tag,
                    },
                );
                if outcome.tag_clicked {
                    tag_change = Some(row.id.clone());
                }
                if outcome.clicked || outcome.double_clicked {
                    open = Some(row.route);
                }
            }
        });
        if let Some(id) = tag_change {
            app.store.cycle_tag(&id);
        }
        let entered = ui.input(|i| i.key_pressed(Key::Enter));
        if let Some(route) = open.or_else(|| entered.then(|| rows[0].route)) {
            app.show_search = false;
            app.navigate(route);
        }
    }

    chrome::bottom_hint(
        ui,
        content,
        "Type to search · Enter opens the first match · Esc closes",
        app.store.last_error(),
    );
}

impl EnvelistApp {
    fn search_rows(&self, now: DateTime<Utc>) -> Vec<SearchRow> {
        let query = self.search_query.trim();
        let matches: Vec<&Entry> = if query.is_empty() {
            Vec::new()
        } else {
            self.store
                .entries()
                .iter()
                .filter(|entry| search_matches(entry, query))
                .collect()
        };

        matches
            .into_iter()
            .map(|entry| SearchRow {
                id: entry.id.clone(),
                text: entry.text.clone(),
                meta: match (entry.done_at, entry.kind.is_todo()) {
                    (Some(done_at), true) => {
                        time_fmt::done_meta(done_at, now.with_timezone(&Local), self.settings.clock)
                    }
                    (_, true) => time_fmt::age(entry.created_at, now),
                    (_, false) => time_fmt::relative(entry.created_at, now),
                },
                done: entry.is_archived(),
                tag: entry.tag,
                route: route_for(entry),
            })
            .collect()
    }

    /// Opens search from the keyboard shortcut: focuses the field and steps out
    /// of Preferences if it was open.
    pub(crate) fn toggle_search(&mut self) {
        self.show_search = !self.show_search;
        if self.show_search {
            self.focus_search_field = true;
            self.show_preferences = false;
            self.editing = None;
            self.confirming = None;
        }
    }
}

fn route_for(entry: &Entry) -> Route {
    if entry.kind.is_todo() {
        if entry.done {
            Route::Archived
        } else {
            Route::Todo
        }
    } else {
        Route::Notes
    }
}

/// Case-insensitive substring match over an entry's text.
fn search_matches(entry: &Entry, query: &str) -> bool {
    entry.text.to_lowercase().contains(&query.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    fn entry(text: &str, kind: Kind, done: bool) -> Entry {
        Entry {
            id: text.to_owned(),
            text: text.to_owned(),
            kind,
            done,
            created_at: Utc::now(),
            done_at: done.then(Utc::now),
            tag: None,
        }
    }

    #[test]
    fn matching_is_case_insensitive() {
        let todo = entry("Buy Oat Milk", Kind::Todo, false);
        assert!(search_matches(&todo, "oat"));
        assert!(search_matches(&todo, "MILK"));
        assert!(!search_matches(&todo, "bread"));
    }

    #[test]
    fn each_kind_opens_its_own_list() {
        assert_eq!(route_for(&entry("open", Kind::Todo, false)), Route::Todo);
        assert_eq!(route_for(&entry("done", Kind::Todo, true)), Route::Archived);
        assert_eq!(route_for(&entry("note", Kind::Note, false)), Route::Notes);
    }
}
