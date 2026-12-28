#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod components;
mod model;
mod platform;
mod reports;
mod route;
mod screens;
mod settings;
mod text;
mod theme;
mod time_fmt;
mod update;

use crate::theme::{MIN_H, MIN_W};

fn main() -> eframe::Result<()> {
    #[cfg(windows)]
    if update::windows::run_helper_if_requested() {
        return Ok(());
    }
    #[cfg(windows)]
    update::windows::cleanup_old_helpers();

    let settings = settings::Settings::load();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Envelist")
        .with_min_inner_size([MIN_W, MIN_H])
        .with_resizable(true);

    match settings
        .window
        .map(|state| (state, settings::valid_window(&state)))
    {
        Some((_, Some(valid))) => {
            viewport = viewport
                .with_inner_size([valid.w, valid.h])
                .with_position([valid.x, valid.y]);
        }
        Some((state, None)) => {
            // The saved monitor is gone: keep the size, re-center on the primary.
            let w = state.w.clamp(MIN_W, 6000.0);
            let h = state.h.clamp(MIN_H, 4000.0);
            let (x, y) = settings::center_of_primary(w, h);
            viewport = viewport.with_inner_size([w, h]).with_position([x, y]);
        }
        None => {
            let centered = settings::centered_default();
            viewport = viewport
                .with_inner_size([centered.w, centered.h])
                .with_position([centered.x, centered.y]);
        }
    }

    if settings.always_on_top {
        viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnTop);
    }

    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/envelist-256.png"))
    {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Envelist",
        options,
        Box::new(|cc| Ok(Box::new(app::EnvelistApp::new(cc)))),
    )
}
