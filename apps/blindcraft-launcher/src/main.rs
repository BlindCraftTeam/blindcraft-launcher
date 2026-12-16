//! BlindCraft Launcher: install, update and open the BlindCraft Team's apps.
//!
//! `--background` starts it in the tray (Start at login uses it). `--mcp` runs it as an MCP
//! server for AI assistants on standard input and output, with no window (docs/MCP.md).
//! `--write-icons <folder>` writes the icon as PNG files for packaging and exits.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod single_instance;
mod tray;

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use blindcraft_native::log;

fn main() {
    use_host_folders();
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--write-icons") {
        let dir = args.get(i + 1).map(String::as_str).unwrap_or("icons");
        match blindcraft_ui::icon::write_pngs(std::path::Path::new(dir)) {
            Ok(()) => println!("icons written to {dir}"),
            Err(e) => {
                eprintln!("icons could not be written: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--mcp") {
        // No window and no single-instance claim: it runs beside an open window, with a log of
        // its own.
        log::init_as("blindcraft-launcher-mcp");
        blindcraft_ui::mcp::run();
        return;
    }
    let background = args.iter().any(|a| a == "--background");
    // Before the log opens: a second copy only hands over, and mustn't rotate the first copy's log.
    // Just after an update, the old copy is still quitting: wait for it rather than hand over.
    let mut claimed = single_instance::claim();
    if args.iter().any(|a| a == "--after-update") {
        for _ in 0..40 {
            if !matches!(claimed, Ok(None)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
            claimed = single_instance::try_claim();
        }
    }
    if matches!(claimed, Ok(None)) {
        eprintln!("BlindCraft Launcher is already running; it was asked to show its window.");
        return;
    }
    log::init();
    let listener = match claimed {
        Ok(listener) => listener,
        Err(e) => {
            log::line(format!("single instance: {e}; running anyway"));
            None
        }
    };
    let (tx, rx) = tray::commands();
    let rx = Arc::new(Mutex::new(rx));
    let closed_to_tray = Arc::new(AtomicBool::new(false));
    // The repaint hook of whichever window is open, for the tray and the single-instance listener.
    let waker: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let wake = {
        let waker = waker.clone();
        move || {
            if let Ok(w) = waker.lock()
                && let Some(ctx) = w.as_ref()
            {
                ctx.request_repaint();
            }
        }
    };
    if let Some(listener) = listener {
        single_instance::listen(listener, tx.clone(), wake.clone());
    }
    // On Linux the tray talks D-Bus on its own thread, so it's made once and outlives each
    // window. On Windows and macOS it's made with the window, on the main thread.
    let linux_tray: Option<Rc<tray::Tray>> = if cfg!(target_os = "linux") {
        match tray::Tray::new(tx.clone(), wake.clone()) {
            Ok(t) => Some(Rc::new(t)),
            Err(e) => {
                log::line(format!("tray: not available: {e}"));
                None
            }
        }
    } else {
        None
    };
    let mut first = true;
    // OpenGL first, as everywhere; wgpu (Direct3D on Windows) if this computer has no OpenGL 2,
    // such as a virtual machine or a Windows without a graphics driver.
    let mut renderer = blindcraft_ui::Renderer::Glow;
    loop {
        let (w_rx, w_tx, w_wake, w_waker, w_closed) = (rx.clone(), tx.clone(), wake.clone(), waker.clone(), closed_to_tray.clone());
        let w_tray = linux_tray.clone();
        let start = move |ctx: &egui::Context| {
            if let Ok(mut w) = w_waker.lock() {
                *w = Some(ctx.clone());
            }
            let tray: Option<Rc<tray::Tray>> = match w_tray {
                Some(t) => Some(t),
                None if !cfg!(target_os = "linux") => match tray::Tray::new(w_tx, w_wake) {
                    Ok(t) => Some(Rc::new(t)),
                    Err(e) => {
                        log::line(format!("tray: not available: {e}"));
                        None
                    }
                },
                None => None,
            };
            let on_updates: Option<Box<dyn Fn(usize)>> = tray.clone().map(|t| Box::new(move |n: usize| t.set_updates(n)) as Box<dyn Fn(usize)>);
            blindcraft_ui::Hooks {
                notify: Some(Box::new(notify)),
                has_tray: tray.is_some(),
                tray: Some(w_rx),
                closed_to_tray: Some(w_closed),
                on_updates,
                keep_alive: tray.map(|t| Box::new(t) as Box<dyn std::any::Any>),
            }
        };
        if let Err(e) = blindcraft_ui::run(start, background && first, renderer) {
            log::line(format!("the window could not be opened with {renderer}: {e}"));
            if renderer == blindcraft_ui::Renderer::Glow {
                renderer = blindcraft_ui::Renderer::Wgpu;
                log::line("window: trying again with wgpu");
                continue;
            }
            blindcraft_native::alert::error(
                "BlindCraft Launcher can't open its window",
                &format!(
                    "BlindCraft Launcher could not open its window on this computer, with OpenGL or with Direct3D, Vulkan or Metal.\n\n{e}\n\nUpdating the computer's graphics driver may help. The details are in {}.",
                    log::path().display()
                ),
            );
            std::process::exit(1);
        }
        first = false;
        if let Ok(mut w) = waker.lock() {
            *w = None;
        }
        if !closed_to_tray.swap(false, Ordering::Relaxed) {
            break;
        }
        // The window is closed into the tray: wait for the tray (or a second copy) to ask for it,
        // checking for updates on the usual schedule meanwhile.
        log::line("window: closed into the tray; waiting");
        if !wait_in_tray(&rx, linux_tray.as_deref()) {
            break;
        }
    }
    log::line("exit");
}

/// Waits while the window is closed into the tray. Returns true to open the window again, false
/// to quit.
fn wait_in_tray(rx: &Arc<Mutex<std::sync::mpsc::Receiver<blindcraft_ui::TrayCommand>>>, tray: Option<&tray::Tray>) -> bool {
    use blindcraft_ui::TrayCommand;
    let mut announced: Vec<(String, String)> = Vec::new();
    loop {
        let settings = blindcraft_ui::settings::Settings::load();
        let every = settings.check_every.seconds().unwrap_or(24 * 3600).max(600) as u64;
        let since = settings.last_check.map(|t| (chrono_now() - t).max(0) as u64).unwrap_or(every);
        let wait = Duration::from_secs(every.saturating_sub(since).max(60));
        let command = match rx.lock() {
            Ok(rx) => rx.recv_timeout(wait),
            Err(_) => return false,
        };
        match command {
            Ok(TrayCommand::Show | TrayCommand::Toggle) => return true,
            Ok(TrayCommand::Quit) => return false,
            Ok(TrayCommand::Check) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if settings.check_every.seconds().is_none() && command.is_err() {
                    continue;
                }
                let updates = blindcraft_ui::background_check();
                if let Some(t) = tray {
                    t.set_updates(updates.len());
                }
                let new: Vec<_> = updates.iter().filter(|u| !announced.contains(u)).cloned().collect();
                if !new.is_empty() && settings.notify {
                    let names: Vec<String> = new.iter().map(|(n, v)| format!("{n} {v}")).collect();
                    notify("BlindCraft updates", &format!("Update available: {}.", names.join(", ")));
                }
                announced.extend(new);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return false,
        }
    }
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// A desktop notification, sent from its own thread (some systems block while showing it).
fn notify(title: &str, body: &str) {
    let (title, body) = (title.to_string(), body.to_string());
    std::thread::spawn(move || {
        let mut n = notify_rust::Notification::new();
        n.summary(&title).body(&body).appname("BlindCraft Launcher");
        #[cfg(all(unix, not(target_os = "macos")))]
        n.icon("io.github.BlindCraftTeam.Launcher");
        match n.show() {
            Ok(_) => log::line(format!("notification: {title}: {body}")),
            Err(e) => log::line(format!("notification failed: {e}")),
        }
    });
}

/// As a Flatpak, the launcher keeps its settings and installs apps, menu entries and fonts in the
/// same folders as any other copy (`~/.local/share`, `~/.config/autostart`), not in the sandbox's
/// own `~/.var/app` folders, so the apps it installs and the host see them.
fn use_host_folders() {
    if std::env::var_os("FLATPAK_ID").is_none() {
        return;
    }
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return };
    // SAFETY: first thing in main, before any other thread exists.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", home.join(".local/share"));
        std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
    }
}
