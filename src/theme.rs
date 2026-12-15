//! Single source of truth for the design system: color tokens, type scale,
//! spacing, radii and strokes.
//!
//! The design values are defaults. At runtime the active palette, type scale and
//! font families live behind a lock, so preferences can change them without a
//! restart, and every call site reads through `p()` / `t()` instead of a const.
//!
//! The full token and type tables are kept even where no screen uses a value
//! yet, so the palette and scale cannot drift from the design file.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

/// Every color token, in the design's own naming.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub background: Color32,
    pub row_alternate: Color32,
    pub surface: Color32,
    pub surface_raised: Color32,
    pub surface_sunken: Color32,
    pub input: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_subtle: Color32,
    pub primary: Color32,
    pub primary_hover: Color32,
    pub on_primary: Color32,
    pub focus: Color32,
    pub accent: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub info: Color32,
    pub success_text: Color32,
    pub danger_text: Color32,
}

/// `Text subtle` is `#A0A6AF` in the design file. The handoff text's `#80848E`
/// dates from an older palette and fails WCAG AA on Background and Surface.
pub const DESIGN: Palette = Palette {
    background: Color32::from_rgb(0x31, 0x33, 0x38),
    row_alternate: Color32::from_rgb(0x2B, 0x2D, 0x31),
    surface: Color32::from_rgb(0x2B, 0x2D, 0x31),
    surface_raised: Color32::from_rgb(0x38, 0x3A, 0x40),
    surface_sunken: Color32::from_rgb(0x1E, 0x1F, 0x22),
    input: Color32::from_rgb(0x38, 0x3A, 0x40),
    hover: Color32::from_rgb(0x35, 0x37, 0x3C),
    selected: Color32::from_rgb(0x34, 0x4F, 0x86),
    border: Color32::from_rgb(0x3F, 0x41, 0x47),
    border_strong: Color32::from_rgb(0x1F, 0x20, 0x23),
    text: Color32::from_rgb(0xDB, 0xDE, 0xE1),
    text_muted: Color32::from_rgb(0x94, 0x9B, 0xA4),
    text_subtle: Color32::from_rgb(0xA0, 0xA6, 0xAF),
    primary: Color32::from_rgb(0x58, 0x65, 0xF2),
    primary_hover: Color32::from_rgb(0x47, 0x52, 0xC4),
    on_primary: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    focus: Color32::from_rgb(0x58, 0x65, 0xF2),
    accent: Color32::from_rgb(0xEB, 0x45, 0x9E),
    success: Color32::from_rgb(0x23, 0xA5, 0x5A),
    warning: Color32::from_rgb(0xF0, 0xB2, 0x32),
    danger: Color32::from_rgb(0xDA, 0x37, 0x3C),
    info: Color32::from_rgb(0x00, 0xA8, 0xFC),
    success_text: Color32::from_rgb(0x57, 0xC5, 0x7E),
    danger_text: Color32::from_rgb(0xF2, 0x7A, 0x7E),
};

/// `(key, label)` for every token, in the order the settings panel lists them.
pub const TOKENS: [(&str, &str); 24] = [
    ("background", "Background"),
    ("row_alternate", "Alternate row"),
    ("surface", "Surface"),
    ("surface_raised", "Surface raised"),
    ("surface_sunken", "Surface sunken"),
    ("input", "Input"),
    ("hover", "Hover"),
    ("selected", "Selected"),
    ("border", "Border"),
    ("border_strong", "Border strong"),
    ("text", "Text"),
    ("text_muted", "Text muted"),
    ("text_subtle", "Text subtle"),
    ("primary", "Primary"),
    ("primary_hover", "Primary hover"),
    ("on_primary", "On primary"),
    ("focus", "Focus"),
    ("accent", "Accent"),
    ("success", "Success"),
    ("warning", "Warning"),
    ("danger", "Danger"),
    ("info", "Info"),
    ("success_text", "Success text"),
    ("danger_text", "Danger text"),
];

impl Palette {
    pub fn get(&self, key: &str) -> Color32 {
        match key {
            "background" => self.background,
            "row_alternate" => self.row_alternate,
            "surface" => self.surface,
            "surface_raised" => self.surface_raised,
            "surface_sunken" => self.surface_sunken,
            "input" => self.input,
            "hover" => self.hover,
            "selected" => self.selected,
            "border" => self.border,
            "border_strong" => self.border_strong,
            "text" => self.text,
            "text_muted" => self.text_muted,
            "text_subtle" => self.text_subtle,
            "primary" => self.primary,
            "primary_hover" => self.primary_hover,
            "on_primary" => self.on_primary,
            "focus" => self.focus,
            "accent" => self.accent,
            "success" => self.success,
            "warning" => self.warning,
            "danger" => self.danger,
            "info" => self.info,
            "success_text" => self.success_text,
            "danger_text" => self.danger_text,
            _ => self.text,
        }
    }

    pub fn set(&mut self, key: &str, color: Color32) {
        let slot = match key {
            "background" => &mut self.background,
            "row_alternate" => &mut self.row_alternate,
            "surface" => &mut self.surface,
            "surface_raised" => &mut self.surface_raised,
            "surface_sunken" => &mut self.surface_sunken,
            "input" => &mut self.input,
            "hover" => &mut self.hover,
            "selected" => &mut self.selected,
            "border" => &mut self.border,
            "border_strong" => &mut self.border_strong,
            "text" => &mut self.text,
            "text_muted" => &mut self.text_muted,
            "text_subtle" => &mut self.text_subtle,
            "primary" => &mut self.primary,
            "primary_hover" => &mut self.primary_hover,
            "on_primary" => &mut self.on_primary,
            "focus" => &mut self.focus,
            "accent" => &mut self.accent,
            "success" => &mut self.success,
            "warning" => &mut self.warning,
            "danger" => &mut self.danger,
            "info" => &mut self.info,
            "success_text" => &mut self.success_text,
            "danger_text" => &mut self.danger_text,
            _ => return,
        };
        *slot = color;
    }

    /// Applies saved `#rrggbb` overrides on top of the design palette.
    pub fn with_overrides(overrides: &BTreeMap<String, String>) -> Self {
        let mut palette = DESIGN;
        for (key, value) in overrides {
            if let Some(color) = parse_hex(value) {
                palette.set(key, color);
            }
        }
        palette
    }

    pub fn hex(color: Color32) -> String {
        format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
    }
}

pub fn parse_hex(value: &str) -> Option<Color32> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

/// Accepts `rgb(88, 101, 242)`, `88, 101, 242` and the same with `rgb` but no
/// parentheses. Components must be decimal bytes.
pub fn parse_rgb(value: &str) -> Option<Color32> {
    let value = value.trim();
    let value = value
        .strip_prefix("rgb")
        .or_else(|| value.strip_prefix("RGB"))
        .unwrap_or(value)
        .trim();
    let value = value
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(value);
    let mut parts = value.split(',').map(|part| part.trim().parse::<u8>());
    let r = parts.next()?.ok()?;
    let g = parts.next()?.ok()?;
    let b = parts.next()?.ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(Color32::from_rgb(r, g, b))
}

/// The same color in `rgb(r, g, b)` form, for the editable field.
pub fn rgb_text(color: Color32) -> String {
    format!("rgb({}, {}, {})", color.r(), color.g(), color.b())
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

pub const APP_W: f32 = 1000.0;
pub const APP_H: f32 = 680.0;
pub const MIN_W: f32 = 720.0;
pub const MIN_H: f32 = 480.0;
pub const RAIL_W: f32 = 220.0;
pub const RAIL_W_COLLAPSED: f32 = 64.0;
/// Horizontal content inset (content padding 20/28).
pub const CONTENT_PAD_X: f32 = 28.0;
pub const CONTENT_PAD_Y: f32 = 20.0;
pub const ROW_H: f32 = 38.0;
pub const CHECKBOX: f32 = 18.0;
pub const TAB_H: f32 = 36.0;
pub const TAB_W: f32 = 204.0;
pub const FIELD_H: f32 = 36.0;
pub const STAT_CARD_W: f32 = 172.0;
pub const STAT_CARD_H: f32 = 100.0;
pub const CHART_CARD_H: f32 = 188.0;
pub const ICON: f32 = 16.0;
pub const ICON_STROKE: f32 = 1.5;
pub const HAIRLINE: f32 = 1.0;
pub const FOCUS_STROKE: f32 = 2.0;
/// Minimum interactive target edge, where the design leaves room for it.
pub const MIN_TARGET: f32 = 44.0;

pub mod space {
    pub const S4: f32 = 4.0;
    pub const S8: f32 = 8.0;
    pub const S12: f32 = 12.0;
    pub const S16: f32 = 16.0;
    pub const S20: f32 = 20.0;
    pub const S24: f32 = 24.0;
    pub const S32: f32 = 32.0;
    pub const S40: f32 = 40.0;
    pub const S48: f32 = 48.0;
    pub const S64: f32 = 64.0;
}

pub mod radius {
    pub const SM: u8 = 4;
    pub const MD: u8 = 8;
    pub const LG: u8 = 12;
}

// ---------------------------------------------------------------------------
// Type scale
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    pub size: f32,
    pub line: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct TypeScale {
    pub display: TypeStyle,
    pub h1: TypeStyle,
    pub h2: TypeStyle,
    pub h3: TypeStyle,
    pub body_large: TypeStyle,
    pub body: TypeStyle,
    pub body_small: TypeStyle,
    pub label: TypeStyle,
    pub sub: TypeStyle,
    pub field: TypeStyle,
    pub title_small: TypeStyle,
    pub caption: TypeStyle,
    pub code: TypeStyle,
    pub meta: TypeStyle,
    pub summary: TypeStyle,
}

pub const DEFAULT_BODY: f32 = 14.0;
pub const MIN_BODY: f32 = 11.0;
pub const MAX_BODY: f32 = 20.0;

impl TypeScale {
    /// Every size is the design value scaled from the body size, so the whole
    /// UI grows or shrinks together.
    pub fn from_body(body_size: f32) -> Self {
        let scale = (body_size.clamp(MIN_BODY, MAX_BODY)) / DEFAULT_BODY;
        let s = |size: f32, line: f32| TypeStyle {
            size: (size * scale * 2.0).round() / 2.0,
            line: (line * scale * 2.0).round() / 2.0,
        };
        Self {
            display: s(35.0, 42.0),
            h1: s(29.0, 34.0),
            h2: s(24.0, 28.0),
            h3: s(20.0, 24.0),
            body_large: s(17.0, 26.0),
            body: s(14.0, 22.0),
            body_small: s(12.0, 18.0),
            label: s(13.0, 20.0),
            sub: s(13.0, 20.0),
            field: s(14.0, 20.0),
            title_small: s(14.0, 20.0),
            caption: s(10.0, 16.0),
            code: s(12.0, 18.0),
            meta: s(12.0, 22.0),
            summary: s(12.0, 16.0),
        }
    }
}

impl Default for TypeScale {
    fn default() -> Self {
        Self::from_body(DEFAULT_BODY)
    }
}

pub const FAMILY_UI: &str = "Envelist UI";
pub const FAMILY_UI_BOLD: &str = "Envelist UI Bold";
pub const FAMILY_MONO: &str = "JetBrains Mono";

// ---------------------------------------------------------------------------
// Runtime state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Design {
    palette: Palette,
    types: TypeScale,
}

pub const DEFAULT_TYPES: TypeScale = TypeScale {
    display: TypeStyle {
        size: 35.0,
        line: 42.0,
    },
    h1: TypeStyle {
        size: 29.0,
        line: 34.0,
    },
    h2: TypeStyle {
        size: 24.0,
        line: 28.0,
    },
    h3: TypeStyle {
        size: 20.0,
        line: 24.0,
    },
    body_large: TypeStyle {
        size: 17.0,
        line: 26.0,
    },
    body: TypeStyle {
        size: 14.0,
        line: 22.0,
    },
    body_small: TypeStyle {
        size: 12.0,
        line: 18.0,
    },
    label: TypeStyle {
        size: 13.0,
        line: 20.0,
    },
    sub: TypeStyle {
        size: 13.0,
        line: 20.0,
    },
    field: TypeStyle {
        size: 14.0,
        line: 20.0,
    },
    title_small: TypeStyle {
        size: 14.0,
        line: 20.0,
    },
    caption: TypeStyle {
        size: 10.0,
        line: 16.0,
    },
    code: TypeStyle {
        size: 12.0,
        line: 18.0,
    },
    meta: TypeStyle {
        size: 12.0,
        line: 22.0,
    },
    summary: TypeStyle {
        size: 12.0,
        line: 16.0,
    },
};

static CURRENT: RwLock<Design> = RwLock::new(Design {
    palette: DESIGN,
    types: DEFAULT_TYPES,
});

pub fn p() -> Palette {
    CURRENT.read().map(|d| d.palette).unwrap_or(DESIGN)
}

pub fn t() -> TypeScale {
    CURRENT
        .read()
        .map(|d| d.types)
        .unwrap_or_else(|_| TypeScale::default())
}

pub fn display() -> TypeStyle {
    t().display
}
pub fn h1() -> TypeStyle {
    t().h1
}
pub fn h2() -> TypeStyle {
    t().h2
}
pub fn h3() -> TypeStyle {
    t().h3
}
pub fn body_large() -> TypeStyle {
    t().body_large
}
pub fn body() -> TypeStyle {
    t().body
}
pub fn body_small() -> TypeStyle {
    t().body_small
}
pub fn label() -> TypeStyle {
    t().label
}
pub fn sub() -> TypeStyle {
    t().sub
}
pub fn field() -> TypeStyle {
    t().field
}
pub fn title_small() -> TypeStyle {
    t().title_small
}
pub fn caption() -> TypeStyle {
    t().caption
}
pub fn code() -> TypeStyle {
    t().code
}
pub fn meta() -> TypeStyle {
    t().meta
}
pub fn summary() -> TypeStyle {
    t().summary
}

pub fn regular(style: TypeStyle) -> FontId {
    FontId::new(style.size, FontFamily::Name(FAMILY_UI.into()))
}

pub fn semibold(style: TypeStyle) -> FontId {
    FontId::new(style.size, FontFamily::Name(FAMILY_UI_BOLD.into()))
}

pub fn mono(style: TypeStyle) -> FontId {
    FontId::new(style.size, FontFamily::Name(FAMILY_MONO.into()))
}

pub fn hairline(color: Color32) -> Stroke {
    Stroke::new(HAIRLINE, color)
}

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

/// A face loaded from a user-chosen font family. The bytes live in one `Arc`
/// shared with egui's font definitions instead of being copied per apply.
#[derive(Clone)]
pub struct FontFace {
    pub data: Arc<FontData>,
}

pub struct Apply<'a> {
    pub regular: Option<&'a FontFace>,
    pub bold: Option<&'a FontFace>,
    pub body_size: f32,
    pub palette: Palette,
    pub rebuild_fonts: bool,
}

pub fn apply(ctx: &egui::Context, settings: Apply<'_>) {
    let types = TypeScale::from_body(settings.body_size);
    let palette = settings.palette;
    if let Ok(mut design) = CURRENT.write() {
        *design = Design { palette, types };
    }

    // Rebuilding and re-uploading fonts is the expensive part. Family changes
    // need it; palette or type-size changes do not.
    if settings.rebuild_fonts {
        rebuild_fonts(ctx, settings.regular, settings.bold);
    }

    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        style.animation_time = 0.0;
        style.spacing.item_spacing = egui::vec2(0.0, 0.0);
        style.spacing.button_padding = egui::vec2(0.0, 0.0);
        style.spacing.menu_margin = egui::Margin::same(space::S4 as i8);
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: false,
            bar_width: 6.0,
            bar_inner_margin: 0.0,
            bar_outer_margin: 0.0,
            ..Default::default()
        };
        style.text_styles = BTreeMap::from([
            (TextStyle::Small, regular(types.body_small)),
            (TextStyle::Body, regular(types.body)),
            (TextStyle::Button, semibold(types.label)),
            (TextStyle::Heading, regular(types.h2)),
            (TextStyle::Monospace, mono(types.code)),
        ]);
    });
    ctx.set_visuals_of(egui::Theme::Dark, visuals(&palette));
}

fn rebuild_fonts(ctx: &egui::Context, regular: Option<&FontFace>, bold: Option<&FontFace>) {
    let mut fonts = FontDefinitions::default();
    let bundled_regular =
        FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    let bundled_bold = FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.ttf"));
    fonts.font_data.insert(
        "ui-regular".to_owned(),
        match regular {
            Some(face) => face.data.clone(),
            None => Arc::new(bundled_regular),
        },
    );
    fonts.font_data.insert(
        "ui-bold".to_owned(),
        match bold {
            Some(face) => face.data.clone(),
            None => Arc::new(bundled_bold),
        },
    );
    fonts.font_data.insert(
        FAMILY_MONO.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/JetBrainsMono-Regular.ttf"
        ))),
    );

    let default_chain = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let chain = |first: &str| -> Vec<String> {
        let mut names = vec![first.to_owned()];
        names.extend(
            default_chain
                .iter()
                .filter(|name| name.as_str() != first)
                .cloned(),
        );
        names
    };

    fonts
        .families
        .insert(FontFamily::Name(FAMILY_UI.into()), chain("ui-regular"));
    fonts
        .families
        .insert(FontFamily::Name(FAMILY_UI_BOLD.into()), chain("ui-bold"));
    fonts
        .families
        .insert(FontFamily::Name(FAMILY_MONO.into()), chain(FAMILY_MONO));
    ctx.set_fonts(fonts);
}

fn visuals(palette: &Palette) -> egui::Visuals {
    let mut visuals = egui::Visuals::dark();

    visuals.override_text_color = Some(palette.text);
    visuals.window_fill = palette.background;
    visuals.panel_fill = palette.background;
    visuals.extreme_bg_color = palette.input;
    visuals.faint_bg_color = palette.surface;
    visuals.window_stroke = hairline(palette.border);
    visuals.window_corner_radius = CornerRadius::same(radius::LG);
    visuals.menu_corner_radius = CornerRadius::same(radius::MD);
    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;
    visuals.selection.bg_fill = palette.selected;
    visuals.selection.stroke = hairline(palette.text);
    visuals.hyperlink_color = palette.primary;
    visuals.text_cursor.stroke = Stroke::new(HAIRLINE, palette.text);

    let flat = egui::style::WidgetVisuals {
        bg_fill: Color32::TRANSPARENT,
        weak_bg_fill: Color32::TRANSPARENT,
        bg_stroke: Stroke::NONE,
        corner_radius: CornerRadius::same(radius::MD),
        fg_stroke: hairline(palette.text),
        expansion: 0.0,
    };
    visuals.widgets.noninteractive = egui::style::WidgetVisuals {
        fg_stroke: hairline(palette.text_muted),
        ..flat
    };
    visuals.widgets.inactive = flat;
    visuals.widgets.hovered = egui::style::WidgetVisuals {
        bg_fill: palette.hover,
        weak_bg_fill: palette.hover,
        ..flat
    };
    visuals.widgets.active = egui::style::WidgetVisuals {
        bg_fill: palette.selected,
        weak_bg_fill: palette.selected,
        ..flat
    };
    visuals.widgets.open = flat;
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color32) -> f32 {
        let channel = |c: u8| {
            let c = f32::from(c) / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (lighter, darker) = {
            let (la, lb) = (luminance(a), luminance(b));
            if la > lb { (la, lb) } else { (lb, la) }
        };
        (lighter + 0.05) / (darker + 0.05)
    }

    #[test]
    fn text_tokens_meet_wcag_aa() {
        let d = DESIGN;
        let pairs = [
            ("text on background", d.text, d.background),
            ("text on alternate row", d.text, d.row_alternate),
            ("text on surface", d.text, d.surface),
            ("text on selected", d.text, d.selected),
            ("muted on background", d.text_muted, d.background),
            ("muted on alternate row", d.text_muted, d.row_alternate),
            ("muted on surface", d.text_muted, d.surface),
            ("subtle on background", d.text_subtle, d.background),
            ("subtle on alternate row", d.text_subtle, d.row_alternate),
            ("subtle on surface", d.text_subtle, d.surface),
            ("subtle on hover", d.text_subtle, d.hover),
            ("subtle on input", d.text_subtle, d.input),
        ];
        for (name, foreground, background) in pairs {
            let ratio = contrast(foreground, background);
            assert!(ratio >= 4.5, "{name} is {ratio:.2}:1");
        }
    }

    #[test]
    fn status_text_tokens_meet_wcag_aa_on_surface() {
        for foreground in [DESIGN.success_text, DESIGN.danger_text, DESIGN.text_subtle] {
            let ratio = contrast(foreground, DESIGN.surface);
            assert!(ratio >= 4.5, "{foreground:?} on SURFACE is {ratio:.2}:1");
        }
    }

    #[test]
    fn primary_button_label_meets_wcag_aa() {
        let ratio = contrast(DESIGN.on_primary, DESIGN.primary);
        assert!(ratio >= 4.5, "on-primary label is {ratio:.2}:1");
        let hover = contrast(DESIGN.on_primary, DESIGN.primary_hover);
        assert!(hover >= 4.5, "on-primary label on hover is {hover:.2}:1");
    }

    #[test]
    fn overrides_apply_and_round_trip_as_hex() {
        let mut overrides = BTreeMap::new();
        overrides.insert("primary".to_owned(), "#112233".to_owned());
        overrides.insert("nonsense".to_owned(), "#445566".to_owned());
        let palette = Palette::with_overrides(&overrides);
        assert_eq!(palette.primary, Color32::from_rgb(0x11, 0x22, 0x33));
        assert_eq!(Palette::hex(palette.primary), "#112233");
        assert_eq!(palette.text, DESIGN.text);
    }

    #[test]
    fn color_text_inputs_accept_hex_and_rgb_forms() {
        let expected = Color32::from_rgb(0x58, 0x65, 0xF2);
        assert_eq!(parse_hex("#5865F2"), Some(expected));
        assert_eq!(parse_hex("5865f2"), Some(expected));
        assert_eq!(parse_hex("#58 65F2"), None);
        assert_eq!(parse_rgb("rgb(88, 101, 242)"), Some(expected));
        assert_eq!(parse_rgb("88,101,242"), Some(expected));
        assert_eq!(parse_rgb("RGB(88, 101, 242)"), Some(expected));
        assert_eq!(parse_rgb("88, 101"), None);
        assert_eq!(parse_rgb("88, 101, 300"), None);
        assert_eq!(parse_rgb("88, 101, 242, 10"), None);
        assert_eq!(rgb_text(expected), "rgb(88, 101, 242)");
    }

    #[test]
    fn type_scale_grows_and_shrinks_with_the_body_size() {
        let large = TypeScale::from_body(MAX_BODY);
        let small = TypeScale::from_body(MIN_BODY);
        assert!(large.body.size > small.body.size);
        assert!(large.h2.size > small.h2.size);
        assert_eq!(TypeScale::from_body(DEFAULT_BODY).body.size, 14.0);
    }
}
