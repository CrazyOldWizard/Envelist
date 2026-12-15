//! Icon component: one variant per name in the design's Icon set. The artwork
//! comes from the Lucide crate at 16 px / 1.5 px stroke; nothing is hand-drawn.

use egui::{Color32, Rect, Ui};
use egui_lucide::{Lucide, LucideIcon};

use crate::theme;

/// One variant per name in the design's Icon set. Names without a screen that
/// uses them yet stay in the set so the component matches the file one-to-one.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Todo,
    Notes,
    Archive,
    Reports,
    Settings,
    Plus,
    Restore,
    Menu,
    Search,
    Chevron,
    Check,
    Edit,
    Copy,
    Delete,
}

impl Icon {
    fn lucide(self) -> Lucide {
        match self {
            Icon::Todo => Lucide::List,
            Icon::Notes => Lucide::FileText,
            Icon::Archive => Lucide::Archive,
            Icon::Reports => Lucide::ChartColumn,
            Icon::Settings => Lucide::Settings,
            Icon::Plus => Lucide::Plus,
            Icon::Restore => Lucide::RotateCcw,
            Icon::Menu => Lucide::Menu,
            Icon::Search => Lucide::Search,
            Icon::Chevron => Lucide::ChevronDown,
            Icon::Check => Lucide::Check,
            Icon::Edit => Lucide::Pencil,
            Icon::Copy => Lucide::Copy,
            Icon::Delete => Lucide::Trash,
        }
    }

    pub fn image(self, size: f32, stroke: f32, color: Color32) -> egui::Image<'static> {
        LucideIcon::new(self.lucide())
            .size(size)
            .stroke_width(stroke)
            .color(color)
            .image()
    }

    /// Paints the icon centered in `rect` at the design's default size and stroke.
    pub fn paint(self, ui: &Ui, rect: Rect, color: Color32) {
        self.image(theme::ICON, theme::ICON_STROKE, color)
            .paint_at(ui, rect);
    }
}
