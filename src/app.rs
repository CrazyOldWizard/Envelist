//! App state, keyboard map, rail-derived copy and route dispatch.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use egui::{Context, Key, Rect, pos2, vec2};

use crate::model::{Kind, Store, SwitchOutcome};
use crate::reports::{Period, Report};
use crate::route::Route;
use crate::settings::{self, Settings, WindowState};
use crate::theme;
use crate::update::{self, Status as UpdateStatus};

/// How long `Ctrl+Z` can restore a tick.
const UNDO_WINDOW: Duration = Duration::from_secs(5);
/// How long the "copied" hint stays in the bottom bar.
const COPIED_LINGER: Duration = Duration::from_secs(2);
/// Preferences are written this long after the last change.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(600);

pub struct TickLinger {
    pub id: String,
    pub until: Instant,
}

pub struct LastTick {
    pub id: String,
    pub at: Instant,
}

pub struct EditState {
    pub id: String,
    pub buffer: String,
    /// Set for the first frame so the field can take focus without treating
    /// that as "clicked away".
    pub focus: bool,
}

pub struct LoadedFonts {
    pub family: String,
    pub regular: theme::FontFace,
    pub bold: theme::FontFace,
}

/// Editable text for one color token in Preferences. The buffers live here so
/// typing survives the per-frame rebuild of the preferences page.
#[derive(Debug, Default, Clone)]
pub struct ColorInputs {
    pub hex: String,
    pub rgb: String,
}

pub struct EnvelistApp {
    pub route: Route,
    pub store: Store,
    pub composer: String,
    pub focus_composer: bool,
    pub tick_linger: Option<TickLinger>,
    pub last_tick: Option<LastTick>,
    pub hovered_row: Option<String>,
    pub copied_at: Option<Instant>,
    pub editing: Option<EditState>,
    pub confirming: Option<String>,
    pub archived_query: String,
    pub focus_search: bool,
    pub period: Period,
    pub report_run_at: Option<DateTime<Local>>,
    /// True while a text field owns the keyboard, so global shortcuts do not
    /// steal Backspace or Ctrl+Z from typing.
    pub text_focused: bool,

    pub settings: Settings,
    pub show_preferences: bool,
    pub show_search: bool,
    pub focus_search_field: bool,
    pub search_query: String,
    pub settings_dirty: bool,
    pub last_settings_save: Instant,
    pub theme_dirty: bool,
    /// Why the last attempt to change the database folder was refused.
    pub data_error: Option<String>,
    /// What the last successful database-folder change did.
    pub data_notice: Option<String>,
    pub color_inputs: BTreeMap<String, ColorInputs>,
    pub update_status: UpdateStatus,
    update_rx: Option<std::sync::mpsc::Receiver<UpdateStatus>>,
    #[cfg(windows)]
    pub updater: update::windows::Updater,
    #[cfg(windows)]
    offer_update: bool,
    pub font_faces: Option<LoadedFonts>,
    pub font_families: Option<Vec<String>>,
    pub font_error: bool,
    /// False until the first theme apply uploaded a font set to egui.
    fonts_applied: bool,
    applied_font_family: Option<String>,
}

impl EnvelistApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let settings = Settings::load();
        let store = Store::load_for(settings.data_dir.as_deref());
        let mut app = Self {
            route: Route::Todo,
            store,
            composer: String::new(),
            focus_composer: false,
            tick_linger: None,
            last_tick: None,
            hovered_row: None,
            copied_at: None,
            editing: None,
            confirming: None,
            archived_query: String::new(),
            focus_search: false,
            period: Period::Last7Days,
            report_run_at: None,
            text_focused: false,
            settings,
            show_preferences: false,
            show_search: false,
            focus_search_field: false,
            search_query: String::new(),
            settings_dirty: false,
            last_settings_save: Instant::now(),
            theme_dirty: true,
            data_error: None,
            data_notice: None,
            color_inputs: BTreeMap::new(),
            update_status: UpdateStatus::Idle,
            update_rx: None,
            #[cfg(windows)]
            updater: update::windows::Updater::default(),
            #[cfg(windows)]
            offer_update: false,
            font_faces: None,
            font_families: None,
            font_error: false,
            fonts_applied: false,
            applied_font_family: None,
        };
        app.apply_theme(&cc.egui_ctx);
        app
    }

    /// Rebuilds fonts, type scale and visuals from the current preferences.
    /// Font data is only re-uploaded when the family changes; colours and type
    /// sizes update in place.
    pub(crate) fn apply_theme(&mut self, ctx: &Context) {
        if let Some(family) = self.settings.font_family.clone() {
            let loaded = self
                .font_faces
                .as_ref()
                .is_some_and(|faces| faces.family == family);
            if !loaded {
                match settings::load_family(&family) {
                    Some((regular, bold)) => {
                        self.font_faces = Some(LoadedFonts {
                            family,
                            regular,
                            bold,
                        });
                        self.font_error = false;
                    }
                    None => {
                        self.font_error = true;
                        self.settings.font_family = None;
                        self.font_faces = None;
                    }
                }
            }
        } else {
            self.font_faces = None;
        }

        let rebuild_fonts =
            !self.fonts_applied || self.applied_font_family != self.settings.font_family;
        let palette = self.settings.palette();
        let (regular, bold) = match &self.font_faces {
            Some(faces) => (Some(&faces.regular), Some(&faces.bold)),
            None => (None, None),
        };
        theme::apply(
            ctx,
            theme::Apply {
                regular,
                bold,
                body_size: self.settings.body_size,
                palette,
                rebuild_fonts,
            },
        );
        self.fonts_applied = true;
        self.applied_font_family = self.settings.font_family.clone();
        self.theme_dirty = false;
        ctx.request_repaint();
    }

    fn track_window(&mut self, ctx: &Context) {
        let rects = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
        if let (Some(outer), Some(inner)) = rects {
            let state = WindowState {
                x: outer.min.x,
                y: outer.min.y,
                w: inner.width(),
                h: inner.height(),
            };
            let changed = self.settings.window.is_none_or(|prev| {
                (prev.x - state.x).abs() > 1.0
                    || (prev.y - state.y).abs() > 1.0
                    || (prev.w - state.w).abs() > 1.0
                    || (prev.h - state.h).abs() > 1.0
            });
            if changed {
                self.settings.window = Some(state);
                self.settings_dirty = true;
            }
        }
    }

    fn flush_settings(&mut self) {
        if self.settings_dirty && self.last_settings_save.elapsed() >= SAVE_DEBOUNCE {
            self.settings.save();
            self.settings_dirty = false;
            self.last_settings_save = Instant::now();
        }
    }

    /// Saves preferences immediately and keeps the debounce state in sync, so
    /// a folder change is on disk before the database can move on without it.
    fn save_settings_now(&mut self) -> std::io::Result<()> {
        match self.settings.save_checked() {
            Ok(()) => {
                self.settings_dirty = false;
                self.last_settings_save = Instant::now();
                Ok(())
            }
            Err(err) => {
                self.settings_dirty = true;
                Err(err)
            }
        }
    }

    /// Opens a native folder picker and, if a folder is chosen, makes it the
    /// database folder.
    pub(crate) fn choose_data_folder(&mut self) {
        if crate::model::env_data_dir().is_some() {
            return;
        }
        let mut dialog = rfd::FileDialog::new().set_title("Choose a folder for envelist.json");
        if let Some(current_dir) = self.store.path().parent() {
            dialog = dialog.set_directory(current_dir);
        }
        if let Some(folder) = dialog.pick_folder() {
            self.set_data_dir(Some(folder));
        }
    }

    /// Returns to the automatic Documents folder. As with choosing a folder,
    /// an existing database there is opened and a missing one is created from
    /// the current entries.
    pub(crate) fn use_default_data_folder(&mut self) {
        if crate::model::env_data_dir().is_some() {
            return;
        }
        self.set_data_dir(None);
    }

    fn set_data_dir(&mut self, preferred: Option<PathBuf>) {
        self.data_error = None;
        self.data_notice = None;
        let new_path = crate::model::data_path_for(preferred.as_deref());

        if new_path == self.store.path() {
            // Picking the default folder does not need to be stored as an
            // explicit override; normalize it back to "automatic".
            let preferred = if new_path == crate::model::default_data_path() {
                None
            } else {
                preferred
            };
            if self.settings.data_dir != preferred {
                self.settings.data_dir = preferred;
                if let Err(err) = self.save_settings_now() {
                    self.data_error = Some(format!("Cannot save preferences: {err}"));
                }
            }
            return;
        }

        if new_path.is_file() {
            let description = format!(
                "{}\n\nalready exists. Envelist will open that file instead of copying your current entries, and leave the current database at\n{}\n\nin place. If it is a valid Envelist database, its entries will replace the ones shown now.",
                new_path.display(),
                self.store.path().display()
            );
            let confirmed = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Info)
                .set_title("Open existing database?")
                .set_description(description)
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show()
                == rfd::MessageDialogResult::Ok;
            if !confirmed {
                return;
            }
        }

        let outcome = match self.store.switch_to(new_path) {
            Ok(outcome) => outcome,
            Err(err) => {
                self.data_error = Some(err);
                return;
            }
        };

        self.settings.data_dir = preferred;
        if let Err(err) = self.save_settings_now() {
            self.data_error = Some(format!(
                "The database was switched, but the folder preference could not be saved: {err}"
            ));
        }

        // The old list may be gone; never keep transient row state pointing at it.
        self.editing = None;
        self.confirming = None;
        self.hovered_row = None;
        self.tick_linger = None;
        self.last_tick = None;
        self.data_notice = Some(match outcome {
            SwitchOutcome::OpenedExisting => {
                "Opened the existing database in the new folder.".to_owned()
            }
            SwitchOutcome::CreatedFromCurrent => {
                let count = self.store.entries().len();
                let noun = if count == 1 { "entry" } else { "entries" };
                format!(
                    "Copied {count} {noun} into the new folder. The old file was left in place."
                )
            }
            SwitchOutcome::SameFile => "That folder is already in use.".to_owned(),
        });
    }

    pub(crate) fn navigate(&mut self, route: Route) {
        if self.route != route {
            self.route = route;
            self.composer.clear();
            self.focus_composer = false;
            self.focus_search = false;
            self.editing = None;
            self.confirming = None;
            self.hovered_row = None;
        }
        self.show_search = false;
    }

    pub(crate) fn start_edit(&mut self, id: &str, text: &str) {
        self.confirming = None;
        self.editing = Some(EditState {
            id: id.to_owned(),
            buffer: text.to_owned(),
            focus: true,
        });
    }

    pub(crate) fn save_edit(&mut self) {
        if let Some(edit) = self.editing.take() {
            self.store.set_text(&edit.id, &edit.buffer);
        }
    }

    pub(crate) fn cancel_edit(&mut self) {
        self.editing = None;
    }

    /// Stores one color-token override and marks the theme for a rebuild.
    pub(crate) fn set_color(&mut self, key: &str, color: egui::Color32) {
        let hex = theme::Palette::hex(color);
        if self.settings.colors.get(key) == Some(&hex) {
            return;
        }
        self.settings.colors.insert(key.to_owned(), hex);
        self.theme_dirty = true;
        self.settings_dirty = true;
    }

    /// Starts the GitHub release check on a worker thread; the result is picked
    /// up by `poll_updates` on a later frame.
    pub(crate) fn check_for_updates(&mut self, ctx: &Context) {
        if self.updates_busy() {
            return;
        }
        #[cfg(windows)]
        {
            self.offer_update = false;
        }
        self.start_update_check(ctx);
    }

    pub(crate) fn updates_busy(&self) -> bool {
        let checking = matches!(self.update_status, UpdateStatus::Checking);
        #[cfg(windows)]
        {
            checking || self.updater.is_busy()
        }
        #[cfg(not(windows))]
        {
            checking
        }
    }

    fn start_update_check(&mut self, ctx: &Context) {
        #[cfg(windows)]
        self.updater.clear_failure();
        let (tx, rx) = std::sync::mpsc::channel();
        self.update_rx = Some(rx);
        self.update_status = UpdateStatus::Checking;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let status = update::check();
            if tx.send(status).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    #[cfg(windows)]
    pub(crate) fn check_for_update_and_offer(&mut self, ctx: &Context) {
        if self.updates_busy() {
            return;
        }
        self.offer_update = true;
        self.start_update_check(ctx);
    }

    fn poll_updates(&mut self, _ctx: &Context) {
        let mut finished = None;
        if let Some(rx) = &self.update_rx {
            match rx.try_recv() {
                Ok(status) => finished = Some(status),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finished = Some(UpdateStatus::Failed(
                        "the update check stopped unexpectedly".to_owned(),
                    ));
                }
            }
        }
        if let Some(status) = finished {
            self.update_status = status;
            self.update_rx = None;
            #[cfg(windows)]
            self.handle_update_check(_ctx);
        }
        #[cfg(windows)]
        self.poll_update_download(_ctx);
    }

    /// The `Update Envelist…` button asks for a fresh check before offering
    /// anything. This runs only after that check returns and the user has
    /// explicitly chosen to start the download.
    #[cfg(windows)]
    fn handle_update_check(&mut self, ctx: &Context) {
        if !self.offer_update {
            return;
        }
        self.offer_update = false;
        let UpdateStatus::Available {
            version,
            windows_x64,
            ..
        } = self.update_status.clone()
        else {
            return;
        };
        let Some(asset) = windows_x64 else {
            self.updater.fail(
                "This release does not include the standalone Windows x64 executable needed for an in-app update. Use the release page instead.",
            );
            return;
        };
        if asset.sha256.is_none() {
            self.updater.fail(
                "This release does not publish the SHA-256 digest needed to verify an in-app update. Use the release page instead.",
            );
            return;
        }

        let description = format!(
            "Envelist {version} is available for Windows x64 ({:.1} MB). You have {}.\n\nClick OK to download it. Nothing will be installed until you confirm again after the download.",
            asset.size as f64 / (1024.0 * 1024.0),
            update::current_version()
        );
        let confirmed = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Info)
            .set_title(format!("Download Envelist {version}?"))
            .set_description(description)
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show()
            == rfd::MessageDialogResult::Ok;
        if confirmed {
            self.updater.start_download(&version, &asset, ctx);
        }
    }

    /// A verified download is still only a staged file. Installing it needs a
    /// second confirmation, and cancelling here leaves it ready in Preferences.
    #[cfg(windows)]
    fn poll_update_download(&mut self, ctx: &Context) {
        let Some(update::windows::Notice::DownloadFinished { version }) = self.updater.poll()
        else {
            return;
        };
        let description = format!(
            "The update was downloaded and its SHA-256 checksum matches the GitHub release.\n\nClick OK to restart Envelist and replace version {} with {version}. Your notes, settings and database stay where they are.\n\nClick Cancel to keep the update ready in Preferences for now. It will not install automatically.",
            update::current_version()
        );
        let confirmed = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Info)
            .set_title(format!("Restart and install Envelist {version}?"))
            .set_description(description)
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show()
            == rfd::MessageDialogResult::Ok;
        if confirmed {
            self.begin_install_update(ctx);
        }
    }

    #[cfg(windows)]
    pub(crate) fn install_downloaded_update(&mut self, ctx: &Context) {
        self.begin_install_update(ctx);
    }

    #[cfg(windows)]
    fn begin_install_update(&mut self, ctx: &Context) {
        if let Err(err) = self.save_settings_now() {
            self.updater.set_install_error(format!(
                "Could not save Envelist's settings before restarting: {err}. The current version was not changed."
            ));
            return;
        }
        if self.updater.start_install().is_ok() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(crate) fn request_delete(&mut self, id: &str) {
        self.editing = None;
        self.confirming = Some(id.to_owned());
    }

    pub(crate) fn delete_entry(&mut self, id: &str) {
        self.store.remove(id);
        if self.confirming.as_deref() == Some(id) {
            self.confirming = None;
        }
        if self.editing.as_ref().is_some_and(|edit| edit.id == id) {
            self.editing = None;
        }
        if self.last_tick.as_ref().is_some_and(|tick| tick.id == id) {
            self.last_tick = None;
        }
        if self
            .tick_linger
            .as_ref()
            .is_some_and(|linger| linger.id == id)
        {
            self.tick_linger = None;
        }
    }

    pub(crate) fn submit_composer(&mut self) {
        let Some(kind) = self.route.entry_kind() else {
            return;
        };
        let text = std::mem::take(&mut self.composer);
        self.store.add(kind, &text);
        // Enter saves and opens the next line: keep the field ready.
        self.focus_composer = true;
    }

    pub(crate) fn tick(&mut self, id: &str) {
        self.store.tick(id);
        let now = Instant::now();
        let linger = self.settings.tick_linger();
        self.tick_linger = (!linger.is_zero()).then(|| TickLinger {
            id: id.to_owned(),
            until: now + linger,
        });
        self.last_tick = Some(LastTick {
            id: id.to_owned(),
            at: now,
        });
    }

    fn undo_tick(&mut self) {
        let Some(last) = &self.last_tick else {
            return;
        };
        if last.at.elapsed() > UNDO_WINDOW {
            self.last_tick = None;
            return;
        }
        let id = last.id.clone();
        self.store.untick(&id);
        if self
            .tick_linger
            .as_ref()
            .is_some_and(|linger| linger.id == id)
        {
            self.tick_linger = None;
        }
        self.last_tick = None;
    }

    /// Copies one entry's text to the system clipboard.
    pub(crate) fn copy_entry(&mut self, ctx: &Context, id: &str) {
        let Some(entry) = self.store.entries().iter().find(|entry| entry.id == id) else {
            return;
        };
        ctx.copy_text(entry.text.clone());
        self.copied_at = Some(Instant::now());
    }

    /// Copies the hovered entry's text to the system clipboard.
    fn copy_hovered(&mut self, ctx: &Context) {
        let Some(id) = self.hovered_row.clone() else {
            return;
        };
        self.copy_entry(ctx, &id);
    }

    pub(crate) fn copied_recently(&self) -> bool {
        self.copied_at
            .is_some_and(|at| at.elapsed() < COPIED_LINGER)
    }

    fn restore_hovered(&mut self) {
        if self.route != Route::Archived {
            return;
        }
        if let Some(id) = self.hovered_row.clone() {
            self.store.untick(&id);
        }
    }

    fn run_report(&mut self) {
        self.route = Route::Reports;
        self.report_run_at = Some(Local::now());
    }

    fn expire(&mut self, ctx: &Context) {
        let now = Instant::now();
        if self
            .tick_linger
            .as_ref()
            .is_some_and(|linger| now >= linger.until)
        {
            self.tick_linger = None;
        }
        if let Some(linger) = &self.tick_linger {
            ctx.request_repaint_after(linger.until.saturating_duration_since(now));
        }
        if let Some(at) = self.copied_at {
            if at.elapsed() >= COPIED_LINGER {
                self.copied_at = None;
            } else {
                ctx.request_repaint_after(COPIED_LINGER.saturating_sub(at.elapsed()));
            }
        }
        if self
            .last_tick
            .as_ref()
            .is_some_and(|last| last.at.elapsed() >= UNDO_WINDOW)
        {
            self.last_tick = None;
        }
    }

    fn shortcuts(&mut self, ctx: &Context) {
        let typing = self.text_focused;
        let copy = is_copy_event(ctx);
        let (primary, shift, z, n, r, backspace, k, escape) = ctx.input(|i| {
            (
                i.modifiers.ctrl || i.modifiers.command,
                i.modifiers.shift,
                i.key_pressed(Key::Z),
                i.key_pressed(Key::N),
                i.key_pressed(Key::R),
                i.key_pressed(Key::Backspace),
                i.key_pressed(Key::K),
                i.key_pressed(Key::Escape),
            )
        });

        if primary && k {
            self.toggle_search();
            return;
        }
        if self.show_search {
            if escape {
                self.show_search = false;
            }
            return;
        }
        if self.show_preferences {
            if escape {
                self.show_preferences = false;
            }
            return;
        }

        if primary && shift && r {
            self.restore_hovered();
        } else if primary && r {
            self.run_report();
        }
        if primary && n {
            self.navigate(Route::Notes);
            self.focus_composer = true;
        }
        if primary && !shift && z && !typing {
            self.undo_tick();
        }
        if should_copy_hovered(self.route, typing, copy) {
            self.copy_hovered(ctx);
        }
        if backspace
            && !typing
            && self.route == Route::Archived
            && let Some(id) = self.hovered_row.clone()
        {
            self.request_delete(&id);
        }
    }

    pub(crate) fn open_todos(&self) -> usize {
        self.store
            .entries()
            .iter()
            .filter(|entry| entry.is_open_todo())
            .count()
    }

    pub(crate) fn archived_count(&self) -> usize {
        self.store
            .entries()
            .iter()
            .filter(|entry| entry.is_archived())
            .count()
    }

    fn archived_oldest(&self) -> Option<DateTime<Local>> {
        self.store
            .entries()
            .iter()
            .filter(|entry| entry.is_archived())
            .filter_map(|entry| entry.done_at)
            .min()
            .map(|done_at| done_at.with_timezone(&Local))
    }

    pub(crate) fn rail_footer(&self) -> String {
        match self.route {
            Route::Todo => format!("{} open · saved", self.open_todos()),
            Route::Notes => {
                let notes = self
                    .store
                    .entries()
                    .iter()
                    .filter(|entry| entry.kind == Kind::Note)
                    .count();
                format!("{notes} notes · saved")
            }
            Route::Archived | Route::Reports => {
                let count = self.archived_count();
                if count == 0 {
                    "nothing archived".to_owned()
                } else if let Some(oldest) = self.archived_oldest() {
                    format!("{count} archived · since {}", oldest.format("%-d %b"))
                } else {
                    format!("{count} archived")
                }
            }
        }
    }

    pub(crate) fn archived_summary(&self) -> String {
        let count = self.archived_count();
        format!("{count} entries · done entries land here")
    }

    pub(crate) fn export_csv(&mut self, report: &Report, now: DateTime<Local>) {
        let file_name = format!("entries-report-{}.csv", now.format("%Y-%m-%d"));
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(file_name)
            .add_filter("CSV", &["csv"])
            .save_file()
        else {
            return;
        };
        let content = crate::reports::csv(report, now);
        if let Err(err) = std::fs::write(&path, content) {
            eprintln!("envelist: export failed: {err}");
        }
    }
}

fn is_copy_event(ctx: &Context) -> bool {
    ctx.input(|i| {
        i.events
            .iter()
            .any(|event| matches!(event, egui::Event::Copy))
    })
}

fn should_copy_hovered(route: Route, typing: bool, copy: bool) -> bool {
    copy && !typing && matches!(route, Route::Todo | Route::Notes | Route::Archived)
}

impl eframe::App for EnvelistApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.theme_dirty {
            self.apply_theme(&ctx);
        }
        self.expire(&ctx);
        self.poll_updates(&ctx);
        self.track_window(&ctx);
        self.flush_settings();
        self.shortcuts(&ctx);

        let app_rect = ui.max_rect();
        let radius = theme::radius::LG;
        let painter = ui.painter().clone();
        painter.rect_filled(
            app_rect,
            egui::CornerRadius::ZERO,
            theme::p().surface_sunken,
        );
        painter.rect_filled(
            app_rect,
            egui::CornerRadius::same(radius),
            theme::p().background,
        );

        let rail_w = self.settings.rail_width();
        let rail_rect = Rect::from_min_size(app_rect.min, vec2(rail_w, app_rect.height()));
        painter.rect_filled(
            rail_rect,
            egui::CornerRadius {
                nw: radius,
                sw: radius,
                ne: 0,
                se: 0,
            },
            theme::p().surface,
        );

        let content =
            Rect::from_min_max(pos2(app_rect.left() + rail_w, app_rect.top()), app_rect.max);
        painter.rect_filled(
            content,
            egui::CornerRadius {
                nw: 0,
                sw: 0,
                ne: radius,
                se: radius,
            },
            theme::p().background,
        );

        if let Some(route) = self.rail(ui, rail_rect) {
            self.show_preferences = false;
            self.navigate(route);
        }

        if self.show_search {
            crate::screens::search::screen(self, ui, content);
        } else if self.show_preferences {
            crate::screens::preferences::screen(self, ui, content);
        } else {
            match self.route {
                Route::Todo => self.screen_todo(ui, content),
                Route::Notes => self.screen_notes(ui, content),
                Route::Archived => self.screen_archived(ui, content),
                Route::Reports => self.screen_reports(ui, content),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, RawInput, pos2, vec2};

    fn copies_in_frame(events: Vec<Event>) -> bool {
        let ctx = Context::default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0))),
            events,
            ..Default::default()
        };
        let mut copied = false;
        let mut output = ctx.run_ui(input, |ui| {
            copied = is_copy_event(ui.ctx());
        });
        output.textures_delta.clear();
        copied
    }

    #[test]
    fn undo_window_expires_after_five_seconds() {
        assert!(UNDO_WINDOW >= Duration::from_secs(5));
    }

    #[test]
    fn copy_event_copies_hovered_row_only_when_not_typing() {
        assert!(!copies_in_frame(Vec::new()));
        let copy = copies_in_frame(vec![Event::Copy]);
        assert!(copy);
        for route in [Route::Todo, Route::Notes, Route::Archived] {
            assert!(should_copy_hovered(route, false, copy));
            assert!(!should_copy_hovered(route, true, copy));
        }
        assert!(!should_copy_hovered(Route::Reports, false, copy));
    }
}
