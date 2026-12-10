use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

/// Stable tray icon identifier used across setup and live status updates.
pub const TRAY_ID: &str = "pulseforge-tray";

/// Default tray tooltip/title when no timer or break countdown is active.
pub const DEFAULT_TRAY_LABEL: &str = "PulseForge";

/// Initializes the system tray icon, context menu, and click handlers.
pub fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show PulseForge", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit PulseForge", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip(DEFAULT_TRAY_LABEL)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

/// Formats a live timer or break countdown status string for the system tray.
#[must_use]
pub fn format_tray_status(label: &str) -> String {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        DEFAULT_TRAY_LABEL.to_string()
    } else if trimmed.starts_with(DEFAULT_TRAY_LABEL) {
        trimmed.to_string()
    } else {
        format!("{DEFAULT_TRAY_LABEL} — {trimmed}")
    }
}

/// Updates the system tray tooltip (and menu-bar title where supported) with `label`.
pub fn update_tray_status(app: &AppHandle, label: &str) -> Result<(), String> {
    let formatted = format_tray_status(label);
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return Ok(());
    };
    let _ = tray.set_title(Some(&formatted));
    tray.set_tooltip(Some(&formatted))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_tray_status_handles_empty_and_live_labels() {
        assert_eq!(format_tray_status(""), "PulseForge");
        assert_eq!(format_tray_status("   "), "PulseForge");
        assert_eq!(
            format_tray_status("Focus 24:15 | Break in 25m"),
            "PulseForge — Focus 24:15 | Break in 25m"
        );
        assert_eq!(
            format_tray_status("PulseForge — Break 04:59"),
            "PulseForge — Break 04:59"
        );
    }
}
