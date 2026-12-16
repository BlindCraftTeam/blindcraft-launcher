//! A message the person can't miss when the launcher can't open its window at all: the system's
//! own message box (Windows), a zenity or kdialog error dialog (Linux), or an alert (macOS).
//! Screen readers read each of these. Without it the launcher just stopped, silently.

/// Shows `text` under `title` and waits until it is dismissed. Falls back to standard error.
pub fn error(title: &str, text: &str) {
    crate::log::line(format!("alert: {title}: {text}"));
    if !show(title, text) {
        eprintln!("{title}: {text}");
    }
}

#[cfg(windows)]
fn show(title: &str, text: &str) -> bool {
    use winsafe::{co, prelude::*, HWND};
    HWND::NULL.MessageBox(text, title, co::MB::OK | co::MB::ICONERROR | co::MB::SETFOREGROUND).is_ok()
}

#[cfg(target_os = "macos")]
fn show(title: &str, text: &str) -> bool {
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("display alert \"{}\" message \"{}\" as critical", quote(title), quote(text));
    std::process::Command::new("osascript").args(["-e", &script]).status().is_ok_and(|s| s.success())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn show(title: &str, text: &str) -> bool {
    let tries: [(&str, Vec<&str>); 2] = [
        ("zenity", vec!["--error", "--title", title, "--text", text, "--no-markup"]),
        ("kdialog", vec!["--title", title, "--error", text]),
    ];
    tries.iter().any(|(program, args)| crate::util::command(program).args(args).status().is_ok_and(|s| s.success() || s.code() == Some(1)))
}
