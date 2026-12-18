//! BlindCraft Launcher's window: an accessible egui app (AccessKit: Orca, NVDA, Narrator,
//! VoiceOver) that lists the BlindCraft apps and installs, updates, opens and removes them.

pub mod a11y;
mod announcements;
mod app;
mod appearance;
mod brand;
mod cards;
mod catalog;
mod chrome;
mod custom_icons;
mod details;
mod dialogs;
mod fonts;
mod keys;
mod list_view;
mod nvda_page;
pub mod icon;
mod icons;
mod markdown;
pub mod mcp;
mod nightly;
mod self_update;
pub mod settings;
mod settings_page;
mod script_fonts;
mod settings_parts;
pub mod theme;
mod widgets;

pub use app::{background_check, Hooks, LauncherApp, Page, TrayCommand};
pub use eframe::Renderer;

/// Window options: a title that says what this is; it opens at 800 by 600 and is never smaller
/// (the owner, 2026-12-15).
pub fn native_options() -> eframe::NativeOptions {
    // egui sizes the window in its own points, which grow with the text size: divided by the text
    // size the launcher starts at, it opens at 800 by 600 screen pixels at any text size, instead
    // of opening (at 300%) at 2400 by 1800 and shrinking a moment later.
    let settings = settings::Settings::load();
    let system = if settings.follow_system_text { blindcraft_native::appearance::read().text_scale } else { 1.0 };
    let zoom = (settings.zoom * system).max(0.25);
    let size = [800.0 / zoom, 600.0 / zoom];
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(blindcraft_core::catalog::LAUNCHER_NAME)
            .with_app_id("io.github.BlindCraftTeam.Launcher")
            .with_inner_size(size)
            // Never smaller than 800 by 600 (the owner, 2026-12-15): a saved 320 by 320 brought it back tiny.
            .with_min_inner_size(size)
            .with_icon(std::sync::Arc::new(icon::window_icon())),
        // Not restored from the last run: a size saved while the window was away in the tray (320
        // by 320, the minimum) brought it back tiny. eframe still reads a size saved before, so
        // the hook puts 800 by 600 back after it.
        persist_window: false,
        window_builder: Some(Box::new(move |builder| builder.with_inner_size(size))),
        ..Default::default()
    }
}

/// Runs one window until it closes. `start` runs once the window exists, on the main thread
/// (where the tray must be made on Windows and macOS), and returns the hooks; `background`
/// starts the window minimized when there is a tray.
/// `renderer` is OpenGL (glow) unless that failed on this computer: then wgpu, which uses
/// Direct3D on Windows, where Windows draws in software even with no graphics driver.
pub fn run(start: impl FnOnce(&egui::Context) -> Hooks + 'static, background: bool, renderer: eframe::Renderer) -> eframe::Result {
    eframe::run_native(
        blindcraft_core::catalog::LAUNCHER_NAME,
        eframe::NativeOptions { renderer, ..native_options() },
        Box::new(move |cc| {
            let hooks = start(&cc.egui_ctx);
            if background && hooks.has_tray {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            Ok(Box::new(LauncherApp::new(cc, hooks)))
        }),
    )
}
