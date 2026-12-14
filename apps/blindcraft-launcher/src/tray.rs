//! The tray icon: Show BlindCraft Launcher, Check for updates, the BlindCraft Team on GitHub,
//! Quit. Its tooltip says how many updates are waiting.

use std::sync::mpsc::{channel, Receiver, Sender};

use blindcraft_ui::TrayCommand;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct Tray {
    icon: TrayIcon,
}

impl Tray {
    /// Makes the tray icon. `wake` repaints the window so it sees the command, even when hidden.
    pub fn new(tx: Sender<TrayCommand>, wake: impl Fn() + Send + Sync + Clone + 'static) -> Result<Self, String> {
        let show = MenuItem::new("Show BlindCraft Launcher", true, None);
        let check = MenuItem::new("Check for updates", true, None);
        let github = MenuItem::new("BlindCraft Team on GitHub", true, None);
        let quit = MenuItem::new("Quit BlindCraft Launcher", true, None);
        let menu = Menu::new();
        menu.append_items(&[&show, &check, &PredefinedMenuItem::separator(), &github, &PredefinedMenuItem::separator(), &quit])
            .map_err(|e| e.to_string())?;
        let image = tray_icon::Icon::from_rgba(blindcraft_ui::icon::rgba(64), 64, 64).map_err(|e| e.to_string())?;
        let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_icon(image).with_tooltip("BlindCraft Launcher");
        // KDE and GNOME show the id when there's no title, so give it the launcher's name.
        if cfg!(target_os = "linux") {
            builder = builder.with_id("blindcraft-launcher").with_title("BlindCraft Launcher");
        }
        let icon = builder.with_menu_on_left_click(cfg!(target_os = "macos")).build().map_err(|e| e.to_string())?;
        let ids = (show.id().clone(), check.id().clone(), github.id().clone(), quit.id().clone());
        {
            let tx = tx.clone();
            let wake = wake.clone();
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                let command = if e.id == ids.0 {
                    TrayCommand::Show
                } else if e.id == ids.1 {
                    TrayCommand::Check
                } else if e.id == ids.2 {
                    let _ = blindcraft_native::launch::open_path_or_url(blindcraft_core::catalog::ORG_URL);
                    return;
                } else if e.id == ids.3 {
                    TrayCommand::Quit
                } else {
                    return;
                };
                let _ = tx.send(command);
                wake();
            }));
        }
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                let _ = tx.send(TrayCommand::Toggle);
                wake();
            }
        }));
        Ok(Self { icon })
    }

    pub fn set_updates(&self, count: usize) {
        let tip = match count {
            0 => "BlindCraft Launcher".to_string(),
            1 => "BlindCraft Launcher · 1 update available".to_string(),
            n => format!("BlindCraft Launcher · {n} updates available"),
        };
        let _ = self.icon.set_tooltip(Some(&tip));
    }
}

/// A channel for tray commands.
pub fn commands() -> (Sender<TrayCommand>, Receiver<TrayCommand>) {
    channel()
}
