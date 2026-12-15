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
pub mod icon;
mod icons;
mod markdown;
pub mod mcp;
mod nightly;
mod self_update;
pub mod settings;
mod settings_page;
mod settings_parts;
pub mod theme;
mod widgets;

pub use app::{background_check, Hooks, LauncherApp, Page, TrayCommand};

/// Window options: a title that says what this is, a size that fits the list, and a small
/// minimum so the window reflows rather than scrolls sideways (1.4.10).
pub fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(blindcraft_core::catalog::LAUNCHER_NAME)
            .with_app_id("io.github.BlindCraftTeam.Launcher")
            .with_inner_size([760.0, 640.0])
            .with_min_inner_size([320.0, 320.0])
            .with_icon(std::sync::Arc::new(icon::window_icon())),
        persist_window: true,
        ..Default::default()
    }
}

/// Runs one window until it closes. `start` runs once the window exists, on the main thread
/// (where the tray must be made on Windows and macOS), and returns the hooks; `background`
/// starts the window minimized when there is a tray.
pub fn run(start: impl FnOnce(&egui::Context) -> Hooks + 'static, background: bool) -> eframe::Result {
    eframe::run_native(
        blindcraft_core::catalog::LAUNCHER_NAME,
        native_options(),
        Box::new(move |cc| {
            let hooks = start(&cc.egui_ctx);
            if background && hooks.has_tray {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            Ok(Box::new(LauncherApp::new(cc, hooks)))
        }),
    )
}
