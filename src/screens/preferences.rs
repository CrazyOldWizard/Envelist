//! Preferences as a page in the content area, reached from the gear in the rail.
//!
//! It uses the same topbar, padding, divider and scroll well as the four lists,
//! so it reads as part of the app rather than a floating dialog.

use egui::{Align, Align2, Color32, Layout, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2};

use crate::app::EnvelistApp;
use crate::components::button::{self, ButtonStyle};
use crate::components::slider;
use crate::screens::chrome;
use crate::settings::Clock;
use crate::theme::{self, space};
use crate::update::Status as UpdateStatus;

/// A standard Preferences action, sized like the app's other buttons and
/// filled like the hex fields on the Colors card.
fn action_button(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let style = ButtonStyle::Input;
    let width = button::hugging_width(ui, label, style);
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::FIELD_H), Sense::hover());
    button::button(
        ui,
        ("preferences-action", label),
        rect,
        label,
        style,
        enabled,
    )
    .clicked()
}

pub fn screen(app: &mut EnvelistApp, ui: &mut Ui, content: Rect) {
    if app.font_families.is_none() {
        app.font_families = Some(crate::settings::system_families());
    }

    chrome::topbar(
        ui,
        content,
        "Preferences",
        "Saved automatically to settings.json",
        "Esc closes",
    );
    chrome::divider(ui, content, content.top() + 84.0);

    let body = chrome::list_rect(content, 101.0);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(body)
            .layout(Layout::top_down(Align::Min)),
    );
    ScrollArea::vertical()
        .id_salt("preferences-body")
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            appearance(app, ui);
            ui.add_space(space::S16);
            behavior(app, ui);
            ui.add_space(space::S16);
            data(app, ui);
            ui.add_space(space::S16);
            window_section(app, ui);
            ui.add_space(space::S16);
            updates(app, ui);
            ui.add_space(space::S16);
            colors(app, ui);
            ui.add_space(space::S16);
            footer(app, ui);
        });

    done_button(app, ui, content);
    chrome::bottom_hint(
        ui,
        content,
        "Click a tab to go back · reset keeps your entries and database folder",
        app.store.last_error(),
    );
}

/// A bordered card, one per preference group.
fn section<R>(ui: &mut Ui, title: &str, detail: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = egui::Frame::NONE
        .fill(theme::p().surface)
        .stroke(theme::hairline(theme::p().border))
        .corner_radius(egui::CornerRadius::same(theme::radius::LG))
        .inner_margin(egui::Margin::same(space::S16 as i8));
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            heading(ui, title, detail);
            add(ui)
        })
        .inner
}

fn heading(ui: &mut Ui, text: &str, detail: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(text)
                .font(theme::semibold(theme::label()))
                .color(theme::p().text),
        );
        ui.add_space(space::S8);
        ui.label(
            RichText::new(detail)
                .font(theme::regular(theme::summary()))
                .color(theme::p().text_subtle),
        );
    });
    ui.add_space(space::S8);
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::regular(theme::summary()))
            .color(theme::p().text_muted),
    );
}

/// Fixed-width label column so controls line up down the page.
fn field_label(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(140.0, 20.0), Sense::hover());
    let spec = crate::text::Spec::new(
        theme::regular(theme::summary()),
        theme::summary().line,
        theme::p().text_muted,
    );
    crate::text::draw(ui.painter(), rect, egui::Align2::LEFT_CENTER, &spec, text);
}

fn appearance(app: &mut EnvelistApp, ui: &mut Ui) {
    section(ui, "Appearance", "type, font, clock and rows", |ui| {
        ui.horizontal(|ui| {
            field_label(ui, "Size");
            let changed = slider::slider(
                ui,
                "body-size",
                300.0,
                &mut app.settings.body_size,
                slider::SliderSpec {
                    range: theme::MIN_BODY..=theme::MAX_BODY,
                    step: 0.5,
                    suffix: " px",
                },
            );
            if changed {
                app.theme_dirty = true;
                app.settings_dirty = true;
            }
        });

        ui.add_space(space::S8);
        ui.horizontal(|ui| {
            field_label(ui, "Font");
            let current = app
                .settings
                .font_family
                .clone()
                .unwrap_or_else(|| "Bundled Inter".to_owned());
            let families = app.font_families.clone().unwrap_or_default();
            let mut chosen: Option<Option<String>> = None;
            egui::ComboBox::from_id_salt("font-family")
                .width(280.0)
                .selected_text(current)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(app.settings.font_family.is_none(), "Bundled Inter")
                        .clicked()
                    {
                        chosen = Some(None);
                    }
                    ScrollArea::vertical()
                        .id_salt("font-family-list")
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for name in &families {
                                let selected =
                                    app.settings.font_family.as_deref() == Some(name.as_str());
                                if ui.selectable_label(selected, name).clicked() {
                                    chosen = Some(Some(name.clone()));
                                }
                            }
                        });
                });
            if let Some(chosen) = chosen {
                choose_font(app, chosen);
            }
            if app.font_error {
                ui.add_space(space::S8);
                ui.label(
                    RichText::new("That font could not be loaded")
                        .font(theme::regular(theme::summary()))
                        .color(theme::p().danger_text),
                );
            }
        });
        ui.add_space(space::S4);
        caption(
            ui,
            "Any family installed on this machine. The bundled Inter is used by default.",
        );

        ui.add_space(space::S12);
        ui.horizontal(|ui| {
            field_label(ui, "Clock");
            for (clock, label) in [
                (Clock::TwelveHour, "12-hour"),
                (Clock::TwentyFourHour, "24-hour"),
            ] {
                let active = app.settings.clock == clock;
                let style = if active {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Input
                };
                let width = button::hugging_width(ui, label, style);
                let (rect, _) = ui.allocate_exact_size(vec2(width, theme::FIELD_H), Sense::hover());
                let clicked =
                    button::button(ui, ("clock", label), rect, label, style, true).clicked();
                if clicked && !active {
                    app.settings.clock = clock;
                    app.settings_dirty = true;
                }
                ui.add_space(space::S8);
            }
        });
        ui.add_space(space::S4);
        caption(ui, "Archived entries show times in this format.");

        ui.add_space(space::S12);
        ui.horizontal(|ui| {
            field_label(ui, "Rows");
            let toggled = toggle(
                ui,
                "alternate-rows",
                "Alternate row colors",
                &mut app.settings.alternate_rows,
            );
            if toggled {
                app.settings_dirty = true;
            }
        });
        ui.add_space(space::S4);
        caption(
            ui,
            "Every second row from the bottom in Todo and Notes uses the Alternate row color set under Colors.",
        );
    });
}

fn behavior(app: &mut EnvelistApp, ui: &mut Ui) {
    section(ui, "Behavior", "what happens when you tick a todo", |ui| {
        ui.horizontal(|ui| {
            field_label(ui, "Tick delay");
            let mut seconds = app.settings.tick_linger_ms as f32 / 1000.0;
            let changed = slider::slider(
                ui,
                "tick-linger",
                300.0,
                &mut seconds,
                slider::SliderSpec {
                    range: 0.0..=crate::settings::MAX_TICK_LINGER_MS as f32 / 1000.0,
                    step: 0.1,
                    suffix: " s",
                },
            );
            let millis = (seconds * 1000.0).round() as u64;
            if changed && app.settings.tick_linger_ms != millis {
                app.settings.tick_linger_ms = millis;
                app.settings_dirty = true;
            }
        });
        ui.add_space(space::S4);
        caption(
            ui,
            "How long a ticked todo stays visible before leaving the list. At 0 it leaves immediately; Ctrl+Z still restores it for five seconds.",
        );
    });
}

fn data(app: &mut EnvelistApp, ui: &mut Ui) {
    section(ui, "Data", "where the JSON database lives", |ui| {
        let env_override = crate::model::env_data_dir().is_some();
        let custom = app.settings.data_dir.is_some();
        let path = app.store.path().display().to_string();

        ui.horizontal(|ui| {
            field_label(ui, "Database");
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&path)
                            .font(theme::mono(theme::code()))
                            .color(theme::p().text),
                    )
                    .wrap(),
                );
                ui.add_space(space::S8);
                ui.horizontal(|ui| {
                    if action_button(ui, "Change folder…", !env_override) {
                        app.choose_data_folder();
                    }
                    ui.add_space(space::S8);
                    if action_button(ui, "Use default folder", !env_override && custom) {
                        app.use_default_data_folder();
                    }
                });
            });
        });
        ui.add_space(space::S4);
        if let Some(notice) = app.data_notice.clone() {
            ui.label(
                RichText::new(notice)
                    .font(theme::regular(theme::summary()))
                    .color(theme::p().text),
            );
            ui.add_space(space::S4);
        }
        if let Some(error) = app.data_error.clone() {
            ui.add(
                egui::Label::new(
                    RichText::new(error)
                        .font(theme::regular(theme::summary()))
                        .color(theme::p().danger_text),
                )
                .wrap(),
            );
            ui.add_space(space::S4);
        }
        caption(
            ui,
            "To sync with Dropbox, Google Drive, Syncthing or another service, choose a folder inside its synced area; Envelist reads and writes envelist.json there. A folder that already has envelist.json is opened, while one without it gets a copy of your current entries. The old file is left in place.",
        );
        if env_override {
            caption(
                ui,
                "ENVELIST_DATA_DIR is set for this launch and overrides the folder saved here.",
            );
        }
    });
}

fn choose_font(app: &mut EnvelistApp, family: Option<String>) {
    app.settings.font_family = family;
    app.font_faces = None;
    app.theme_dirty = true;
    app.settings_dirty = true;
}

/// A labelled checkbox using the app's Checkbox component, so Preferences and
/// the Todo list show the same control.
fn toggle(ui: &mut Ui, id_salt: &'static str, label: &str, value: &mut bool) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(360.0, 24.0), Sense::hover());
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 9.0),
        vec2(theme::CHECKBOX, theme::CHECKBOX),
    );
    let hit = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.center().y - 22.0),
        egui::pos2(rect.right(), rect.center().y + 22.0),
    );
    let response = crate::components::checkbox::checkbox(ui, id_salt, box_rect, hit, *value);
    let spec = crate::text::Spec::new(
        theme::regular(theme::body()),
        theme::body().line,
        theme::p().text,
    );
    crate::text::draw(
        ui.painter(),
        egui::Rect::from_min_max(egui::pos2(rect.left() + 28.0, rect.top()), rect.max),
        egui::Align2::LEFT_CENTER,
        &spec,
        label,
    );
    if response.clicked() {
        *value = !*value;
        return true;
    }
    false
}

fn window_section(app: &mut EnvelistApp, ui: &mut Ui) {
    section(ui, "Window", "placement and stacking", |ui| {
        ui.horizontal(|ui| {
            field_label(ui, "Stay on top");
            let toggled = toggle(
                ui,
                "stay-on-top",
                "Keep this window above others",
                &mut app.settings.always_on_top,
            );
            if toggled {
                app.settings_dirty = true;
                let level = if app.settings.always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                };
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
            }
        });
        ui.add_space(space::S8);
        ui.horizontal(|ui| {
            field_label(ui, "Placement");
            if action_button(ui, "Center on this screen", true) {
                let size = ui
                    .ctx()
                    .input(|i| i.viewport().inner_rect.map(|r| r.size()))
                    .unwrap_or(vec2(theme::APP_W, theme::APP_H));
                let (x, y) = crate::settings::center_of_primary(size.x, size.y);
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
            }
        });
        caption(
            ui,
            "Size and position are restored on the next start. If the monitor is gone, the window re-centers on the main display.",
        );
    });
}

fn updates(app: &mut EnvelistApp, ui: &mut Ui) {
    section(ui, "Updates", "from GitHub releases", |ui| {
        ui.horizontal(|ui| {
            field_label(ui, "Latest release");
            let checking = app.update_status == UpdateStatus::Checking;
            let busy = app.updates_busy();
            let label = if checking {
                "Checking…"
            } else {
                "Check for updates"
            };
            if action_button(ui, label, !busy) {
                app.check_for_updates(ui.ctx());
            }
            #[cfg(windows)]
            {
                ui.add_space(space::S8);
                if action_button(ui, "Update Envelist", !busy) {
                    app.check_for_update_and_offer(ui.ctx());
                }
            }
        });
        ui.add_space(space::S4);
        match app.update_status.clone() {
            UpdateStatus::Idle => caption(
                ui,
                "Ask GitHub for the latest published release. Nothing is downloaded automatically.",
            ),
            UpdateStatus::Checking => caption(ui, "Contacting GitHub…"),
            UpdateStatus::UpToDate => caption(ui, "You are on the latest release."),
            UpdateStatus::Available { version, url, .. } => {
                caption(ui, &format!("Version {version} is available."));
                ui.add_space(space::S8);
                if action_button(ui, "Open the release page", true) {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            }
            UpdateStatus::Failed(err) => {
                caption(ui, &format!("Could not check for updates: {err}"));
            }
        }
        #[cfg(windows)]
        update_download_status(app, ui);
    });
}

/// The Windows-only download and restart controls. The `Update Envelist`
/// button is not shown on other platforms, where the download formats and
/// replacement rules differ and are still handled on the release page.
#[cfg(windows)]
fn update_download_status(app: &mut EnvelistApp, ui: &mut Ui) {
    use crate::update::windows::State;

    let state = app.updater.state().clone();
    match state {
        State::Idle | State::Installing => {
            if matches!(app.updater.state(), State::Installing) {
                ui.add_space(space::S8);
                caption(
                    ui,
                    "Closing Envelist, replacing the executable and reopening it…",
                );
            }
        }
        State::Failed(err) => {
            ui.add_space(space::S8);
            caption(ui, &format!("Could not update Envelist: {err}"));
        }
        State::Downloading {
            version,
            received,
            total,
        } => {
            ui.add_space(space::S8);
            caption(
                ui,
                &format!(
                    "Downloading Envelist {version}: {:.1} of {:.1} MB.",
                    received as f64 / (1024.0 * 1024.0),
                    total as f64 / (1024.0 * 1024.0)
                ),
            );
            ui.add_space(space::S4);
            let fraction = received as f32 / total.max(1) as f32;
            ui.add(
                egui::ProgressBar::new(fraction)
                    .show_percentage()
                    .desired_width(ui.available_width().min(420.0)),
            );
            ui.add_space(space::S4);
            if action_button(ui, "Cancel download", true) {
                app.updater.cancel_download();
            }
        }
        State::Cancelling { .. } => {
            ui.add_space(space::S8);
            caption(
                ui,
                "Cancelling the download. The current version has not been changed.",
            );
        }
        State::Ready {
            version,
            install_error,
        } => {
            ui.add_space(space::S8);
            caption(
                ui,
                &format!(
                    "Envelist {version} is downloaded and verified. The current version has not been changed yet."
                ),
            );
            if let Some(err) = install_error {
                ui.add_space(space::S4);
                caption(ui, &format!("The installer could not start: {err}"));
            }
            ui.add_space(space::S8);
            ui.horizontal(|ui| {
                if action_button(ui, "Restart and install", true) {
                    app.install_downloaded_update(ui.ctx());
                }
                ui.add_space(space::S8);
                if action_button(ui, "Discard download", true) {
                    app.updater.discard();
                }
            });
        }
    }
}

fn colors(app: &mut EnvelistApp, ui: &mut Ui) {
    section(ui, "Colors", "every token in the theme", |ui| {
        let gap = space::S24;
        let column = ((ui.available_width() - gap) / 2.0).max(240.0);
        for pair in theme::TOKENS.chunks(2) {
            ui.horizontal(|ui| {
                swatch(app, ui, pair[0].0, pair[0].1, column);
                if let Some(&(key, label)) = pair.get(1) {
                    ui.add_space(gap);
                    swatch(app, ui, key, label, column);
                }
            });
            ui.add_space(space::S8);
        }
        ui.add_space(space::S8);
        if action_button(ui, "Reset colors", true) {
            app.settings.colors.clear();
            app.theme_dirty = true;
            app.settings_dirty = true;
        }
        caption(
            ui,
            "Type a hex or rgb(…) value in either field to set a token precisely. Unset tokens use the design defaults; overrides are stored as hex in settings.json.",
        );
    });
}

fn swatch(app: &mut EnvelistApp, ui: &mut Ui, key: &str, label: &str, width: f32) {
    let current = app
        .settings
        .colors
        .get(key)
        .and_then(|hex| theme::parse_hex(hex))
        .unwrap_or_else(|| app.settings.palette().get(key));
    let mut color: Color32 = current;
    ui.allocate_ui_with_layout(
        vec2(width, 50.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            let response = egui::color_picker::color_edit_button_srgba(
                ui,
                &mut color,
                egui::color_picker::Alpha::Opaque,
            );
            if response.changed() {
                app.set_color(key, color);
            }
            ui.add_space(space::S12);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(label)
                        .font(theme::regular(theme::summary()))
                        .color(theme::p().text),
                );
                ui.add_space(space::S4);
                ui.horizontal(|ui| {
                    color_fields(app, ui, key, current, width - 60.0);
                });
            });
        },
    );
}

/// Editable hex and RGB values beside a swatch. Valid text applies live; text
/// that does not parse is left alone until the field loses focus, then reset.
fn color_fields(app: &mut EnvelistApp, ui: &mut Ui, key: &str, current: Color32, width: f32) {
    let hex_id = ui.scope_id().with(("color-hex", key));
    let rgb_id = ui.scope_id().with(("color-rgb", key));
    let hex_focused = ui.memory(|memory| memory.has_focus(hex_id));
    let rgb_focused = ui.memory(|memory| memory.has_focus(rgb_id));

    let canonical_hex = theme::Palette::hex(current);
    let canonical_rgb = theme::rgb_text(current);
    let mut hex = if hex_focused {
        app.color_inputs
            .get(key)
            .map(|inputs| inputs.hex.clone())
            .unwrap_or_else(|| canonical_hex.clone())
    } else {
        canonical_hex.clone()
    };
    let mut rgb = if rgb_focused {
        app.color_inputs
            .get(key)
            .map(|inputs| inputs.rgb.clone())
            .unwrap_or_else(|| canonical_rgb.clone())
    } else {
        canonical_rgb.clone()
    };

    let hex_width = 92.0;
    let rgb_width = (width - hex_width - space::S8).max(120.0);

    let hex_response = ui.add(
        egui::TextEdit::singleline(&mut hex)
            .id(hex_id)
            .font(theme::mono(theme::code()))
            .text_color(theme::p().text)
            .hint_text("Hex")
            .desired_width(hex_width)
            .margin(egui::Margin::symmetric(6, 4)),
    );
    if hex_response.changed()
        && let Some(color) = theme::parse_hex(&hex)
    {
        app.set_color(key, color);
    }
    if hex_response.lost_focus() && theme::parse_hex(&hex).is_none() {
        hex = canonical_hex;
    }

    let rgb_response = ui.add(
        egui::TextEdit::singleline(&mut rgb)
            .id(rgb_id)
            .font(theme::mono(theme::code()))
            .text_color(theme::p().text)
            .hint_text("rgb(0, 0, 0)")
            .desired_width(rgb_width)
            .margin(egui::Margin::symmetric(6, 4)),
    );
    if rgb_response.changed()
        && let Some(color) = theme::parse_rgb(&rgb)
    {
        app.set_color(key, color);
    }
    if rgb_response.lost_focus() && theme::parse_rgb(&rgb).is_none() {
        rgb = canonical_rgb;
    }

    let inputs = app.color_inputs.entry(key.to_owned()).or_default();
    inputs.hex = hex;
    inputs.rgb = rgb;
}

fn footer(app: &mut EnvelistApp, ui: &mut Ui) {
    section(ui, "Reset", "put everything back", |ui| {
        if action_button(ui, "Reset all preferences", true) {
            app.settings.reset_look();
            app.settings.window = None;
            app.settings.rail_collapsed = false;
            app.font_faces = None;
            app.theme_dirty = true;
            app.settings_dirty = true;
        }
        caption(
            ui,
            "Reset restores appearance, window placement and rail settings. Your entries and their database folder are kept.",
        );
    });
}

/// Done is fixed at the bottom right, outside the scrolling body; the running
/// version sits at the very bottom just before it.
fn done_button(app: &mut EnvelistApp, ui: &mut Ui, content: Rect) {
    let label = "Done";
    let width = button::hugging_width(ui, label, ButtonStyle::Input);
    let rect = Rect::from_min_size(
        pos2(
            content.right() - theme::CONTENT_PAD_X - width,
            content.bottom() - theme::CONTENT_PAD_Y - theme::FIELD_H,
        ),
        vec2(width, theme::FIELD_H),
    );

    let version = format!("Envelist v{}", crate::update::current_version());
    let spec = crate::text::Spec::new(
        theme::regular(theme::summary()),
        theme::summary().line,
        theme::p().text_subtle,
    );
    crate::text::draw(
        ui.painter(),
        Rect::from_min_max(
            pos2(rect.left() - 240.0 - space::S16, rect.top()),
            pos2(rect.left() - space::S16, rect.bottom()),
        ),
        Align2::RIGHT_CENTER,
        &spec,
        &version,
    );

    if button::button(
        ui,
        "preferences-done",
        rect,
        label,
        ButtonStyle::Input,
        true,
    )
    .clicked()
    {
        app.show_preferences = false;
    }
}
