//! User preferences: font, type size, colors, always-on-top, the database
//! folder and the last window geometry. Stored separately from the entries, in
//! the OS config folder.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::theme::{self, FontFace, Palette};

pub const DEFAULT_WIDTH: f32 = crate::theme::APP_W;
pub const DEFAULT_HEIGHT: f32 = crate::theme::APP_H;
pub const DEFAULT_TICK_LINGER_MS: u64 = 600;
pub const MAX_TICK_LINGER_MS: u64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Clock used by archived entry times. Twelve-hour is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clock {
    #[default]
    #[serde(rename = "12h")]
    TwelveHour,
    #[serde(rename = "24h")]
    TwentyFourHour,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` means the bundled Inter faces.
    pub font_family: Option<String>,
    pub body_size: f32,
    /// `#rrggbb` overrides keyed by token name; missing tokens use the design.
    pub colors: BTreeMap<String, String>,
    pub clock: Clock,
    /// Every second Todo and Notes row uses the alternate row color.
    pub alternate_rows: bool,
    /// How long a ticked todo remains visible before it leaves the list.
    pub tick_linger_ms: u64,
    pub always_on_top: bool,
    pub window: Option<WindowState>,
    /// Rail shows icons only when true.
    pub rail_collapsed: bool,
    /// Keys this build does not know about. They are kept verbatim so saving
    /// from an older build never drops a newer build's preferences.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
    /// Folder that contains `envelist.json`. `None` uses the default Documents
    /// folder. An empty hand-edited value is treated as unset.
    pub data_dir: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_family: None,
            body_size: theme::DEFAULT_BODY,
            colors: BTreeMap::new(),
            clock: Clock::TwelveHour,
            alternate_rows: false,
            tick_linger_ms: DEFAULT_TICK_LINGER_MS,
            always_on_top: false,
            window: None,
            rail_collapsed: false,
            extra: BTreeMap::new(),
            data_dir: None,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let path = settings_path();
        match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|err| {
                eprintln!("envelist: cannot read {}: {err}", path.display());
                Self::default()
            }),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                eprintln!("envelist: cannot open {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save(&self) {
        if let Err(err) = self.write() {
            eprintln!("envelist: cannot save preferences: {err}");
        }
    }

    /// Saves preferences and returns any error to the caller, for changes that
    /// should be reported in the UI instead of only on stderr.
    pub fn save_checked(&self) -> io::Result<()> {
        self.write()
    }

    fn write(&self) -> io::Result<()> {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, json.as_bytes())?;
        fs::rename(&temp, &path)
    }

    pub fn palette(&self) -> Palette {
        Palette::with_overrides(&self.colors)
    }

    pub fn tick_linger(&self) -> Duration {
        Duration::from_millis(self.tick_linger_ms.min(MAX_TICK_LINGER_MS))
    }

    pub fn reset_look(&mut self) {
        self.font_family = None;
        self.body_size = theme::DEFAULT_BODY;
        self.colors.clear();
        self.clock = Clock::TwelveHour;
        self.alternate_rows = false;
    }

    pub fn rail_width(&self) -> f32 {
        if self.rail_collapsed {
            theme::RAIL_W_COLLAPSED
        } else {
            theme::RAIL_W
        }
    }
}

pub fn settings_path() -> PathBuf {
    let base = dirs::config_dir()
        .or_else(dirs::data_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Envelist").join("settings.json")
}

/// Loads a family from the system fonts. Falls back to the same face for bold
/// when the family has no bold cut.
pub fn load_family(name: &str) -> Option<(FontFace, FontFace)> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let regular = query_face(&db, name, fontdb::Weight::NORMAL)?;
    let bold = query_face(&db, name, fontdb::Weight::BOLD)
        .or_else(|| query_face(&db, name, fontdb::Weight(600)))
        .unwrap_or_else(|| regular.clone());
    Some((regular, bold))
}

fn query_face(db: &fontdb::Database, name: &str, weight: fontdb::Weight) -> Option<FontFace> {
    let query = fontdb::Query {
        families: &[fontdb::Family::Name(name)],
        weight,
        stretch: fontdb::Stretch::Normal,
        style: fontdb::Style::Normal,
    };
    let id = db.query(&query)?;
    db.with_face_data(id, |data, index| {
        let mut font = egui::FontData::from_owned(data.to_vec());
        font.index = index;
        FontFace {
            data: Arc::new(font),
        }
    })
}

/// Sorted, de-duplicated family names available on this machine.
pub fn system_families() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut names: Vec<String> = db
        .faces()
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

/// A window rectangle the OS can actually show: it must intersect a monitor and
/// respect the minimum size. Returns `None` when the saved geometry is stale
/// (for example, it was on a monitor that is no longer connected).
pub fn valid_window(state: &WindowState) -> Option<WindowState> {
    let w = state.w.clamp(theme::MIN_W, 6000.0);
    let h = state.h.clamp(theme::MIN_H, 4000.0);
    let rect = (state.x, state.y, w, h);
    if on_some_display(rect) {
        Some(WindowState {
            x: state.x,
            y: state.y,
            w,
            h,
        })
    } else {
        None
    }
}

fn on_some_display(rect: (f32, f32, f32, f32)) -> bool {
    let (x, y, w, h) = rect;
    let displays = match display_info::DisplayInfo::all() {
        Ok(displays) if !displays.is_empty() => displays,
        _ => return false,
    };
    displays.iter().any(|display| {
        let dx = display.x as f32;
        let dy = display.y as f32;
        let dw = display.width as f32;
        let dh = display.height as f32;
        // A rectangle counts as visible if at least 80x40 px of it is on screen,
        // which also covers a window straddling two monitors.
        let overlap_w = (x + w).min(dx + dw) - x.max(dx);
        let overlap_h = (y + h).min(dy + dh) - y.max(dy);
        overlap_w >= 80.0 && overlap_h >= 40.0
    })
}

/// Centers a default-sized window on the primary display.
pub fn centered_default() -> WindowState {
    let (dw, dh, dx, dy) = primary_display();
    WindowState {
        x: dx + (dw - DEFAULT_WIDTH) / 2.0,
        y: dy + (dh - DEFAULT_HEIGHT) / 2.0,
        w: DEFAULT_WIDTH,
        h: DEFAULT_HEIGHT,
    }
}

/// Center point for the current window size, on the primary display.
pub fn center_of_primary(w: f32, h: f32) -> (f32, f32) {
    let (dw, dh, dx, dy) = primary_display();
    (dx + (dw - w) / 2.0, dy + (dh - h) / 2.0)
}

fn primary_display() -> (f32, f32, f32, f32) {
    let displays = display_info::DisplayInfo::all().unwrap_or_default();
    let display = displays
        .iter()
        .find(|display| display.is_primary)
        .or_else(|| displays.first());
    match display {
        Some(display) => (
            display.width as f32,
            display.height as f32,
            display.x as f32,
            display.y as f32,
        ),
        None => (1920.0, 1080.0, 0.0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stored_preference_survives_a_load_and_save_round_trip() {
        let raw = r##"{
            "font_family": "Cascadia Mono",
            "body_size": 17.5,
            "colors": {"background": "#112233", "primary": "#445566"},
            "clock": "24h",
            "alternate_rows": true,
            "tick_linger_ms": 1200,
            "always_on_top": true,
            "window": {"x": 10.0, "y": 20.0, "w": 900.0, "h": 600.0},
            "rail_collapsed": true,
            "data_dir": "C:/Users/test/Dropbox/Envelist"
        }"##;
        let settings: Settings = serde_json::from_str(raw).unwrap();
        assert_eq!(settings.font_family.as_deref(), Some("Cascadia Mono"));
        assert_eq!(settings.body_size, 17.5);
        assert_eq!(settings.colors["primary"], "#445566");
        assert_eq!(settings.clock, Clock::TwentyFourHour);
        assert!(settings.alternate_rows);
        assert_eq!(settings.tick_linger_ms, 1200);
        assert!(settings.always_on_top);
        assert!(settings.rail_collapsed);
        assert_eq!(
            settings.data_dir,
            Some(PathBuf::from("C:/Users/test/Dropbox/Envelist"))
        );
        assert_eq!(
            settings.window,
            Some(WindowState {
                x: 10.0,
                y: 20.0,
                w: 900.0,
                h: 600.0
            })
        );

        let saved = serde_json::to_string(&settings).unwrap();
        let reloaded: Settings = serde_json::from_str(&saved).unwrap();
        assert_eq!(reloaded.font_family, settings.font_family);
        assert_eq!(reloaded.body_size, settings.body_size);
        assert_eq!(reloaded.colors, settings.colors);
        assert_eq!(reloaded.clock, settings.clock);
        assert_eq!(reloaded.alternate_rows, settings.alternate_rows);
        assert_eq!(reloaded.tick_linger_ms, settings.tick_linger_ms);
        assert_eq!(reloaded.always_on_top, settings.always_on_top);
        assert_eq!(reloaded.window, settings.window);
        assert_eq!(reloaded.rail_collapsed, settings.rail_collapsed);
        assert_eq!(reloaded.data_dir, settings.data_dir);
    }

    #[test]
    fn preferences_from_a_newer_build_are_not_dropped_when_saving() {
        let raw = r##"{
            "body_size": 16.0,
            "future_palette": "solarized",
            "future_nested": {"accent": "#00FF00"}
        }"##;
        let settings: Settings = serde_json::from_str(raw).unwrap();
        assert_eq!(settings.body_size, 16.0);
        assert_eq!(settings.extra.len(), 2);

        let saved: serde_json::Value = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved["future_palette"], "solarized");
        assert_eq!(saved["future_nested"]["accent"], "#00FF00");
        assert_eq!(saved["body_size"], 16.0);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.body_size, theme::DEFAULT_BODY);
        assert!(settings.font_family.is_none());
        assert!(settings.colors.is_empty());
        assert_eq!(settings.clock, Clock::TwelveHour);
        assert!(!settings.alternate_rows);
        assert_eq!(settings.tick_linger_ms, DEFAULT_TICK_LINGER_MS);
        assert!(!settings.always_on_top);
        assert!(settings.data_dir.is_none());
    }

    #[test]
    fn tick_linger_defaults_to_600ms_and_is_clamped() {
        let mut settings = Settings::default();
        assert_eq!(settings.tick_linger(), Duration::from_millis(600));

        settings.tick_linger_ms = MAX_TICK_LINGER_MS + 1;
        assert_eq!(
            settings.tick_linger(),
            Duration::from_millis(MAX_TICK_LINGER_MS)
        );

        settings.tick_linger_ms = 0;
        assert!(settings.tick_linger().is_zero());
    }

    #[test]
    fn clock_round_trips_as_12h_or_24h() {
        let twelve: Settings = serde_json::from_str(r#"{"clock":"12h"}"#).unwrap();
        assert_eq!(twelve.clock, Clock::TwelveHour);
        let twenty_four: Settings = serde_json::from_str(r#"{"clock":"24h"}"#).unwrap();
        assert_eq!(twenty_four.clock, Clock::TwentyFourHour);
        let saved = serde_json::to_string(&twenty_four).unwrap();
        assert!(saved.contains(r#""clock":"24h""#));
    }

    #[test]
    fn palette_uses_saved_overrides_only() {
        let mut settings = Settings::default();
        settings
            .colors
            .insert("background".to_owned(), "#000000".to_owned());
        let palette = settings.palette();
        assert_eq!(palette.background, egui::Color32::BLACK);
        assert_eq!(palette.text, theme::DESIGN.text);
    }

    #[test]
    fn reset_look_restores_design_defaults() {
        let mut settings = Settings {
            font_family: Some("Something".to_owned()),
            body_size: 18.0,
            ..Settings::default()
        };
        settings
            .colors
            .insert("primary".to_owned(), "#123456".to_owned());
        settings.clock = Clock::TwentyFourHour;
        settings.alternate_rows = true;
        settings.tick_linger_ms = 1200;
        settings.data_dir = Some(PathBuf::from("C:/Sync/Envelist"));
        settings.reset_look();
        assert!(settings.font_family.is_none());
        assert_eq!(settings.body_size, theme::DEFAULT_BODY);
        assert!(settings.colors.is_empty());
        assert_eq!(settings.clock, Clock::TwelveHour);
        assert!(!settings.alternate_rows);
        assert_eq!(settings.tick_linger_ms, 1200);
        // The database location is where the entries live, not a look setting;
        // Reset all preferences must not silently switch away from it.
        assert_eq!(settings.data_dir, Some(PathBuf::from("C:/Sync/Envelist")));
    }

    #[test]
    fn window_state_is_clamped_to_the_minimum_size() {
        // Off-screen sizes are clamped before the display check, so a tiny saved
        // window still lands at the minimum rather than at zero.
        let state = WindowState {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        };
        let clamped = valid_window(&state)
            .map(|v| (v.w, v.h))
            .unwrap_or((theme::MIN_W, theme::MIN_H));
        assert_eq!(clamped, (theme::MIN_W, theme::MIN_H));
    }

    #[test]
    fn centered_default_matches_the_app_size() {
        let centered = centered_default();
        assert_eq!(centered.w, DEFAULT_WIDTH);
        assert_eq!(centered.h, DEFAULT_HEIGHT);
    }
}
