use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// Window label for the always-on-top Picture-in-Picture timer widget.
pub const PIP_WINDOW_LABEL: &str = "pip";

/// Frontend route loaded inside the PiP webview window.
pub const PIP_WINDOW_URL: &str = "index.html#/pip";

/// Opens (or focuses if already open) the always-on-top PiP window at `/#/pip`.
pub fn open_pip_window(app: &AppHandle) -> Result<Value, String> {
    if let Some(pip) = app.get_webview_window(PIP_WINDOW_LABEL) {
        let _ = pip.show();
        let _ = pip.unminimize();
        pip.set_focus().map_err(|e| e.to_string())?;
        return Ok(json!({ "ok": true, "open": true }));
    }

    WebviewWindowBuilder::new(
        app,
        PIP_WINDOW_LABEL,
        WebviewUrl::App(PIP_WINDOW_URL.into()),
    )
    .title("PulseForge Timer")
    .inner_size(360.0, 240.0)
    .always_on_top(true)
    .resizable(true)
    .build()
    .map_err(|e| e.to_string())?;

    Ok(json!({ "ok": true, "open": true }))
}

/// Closes the PiP window if open and notifies listeners.
pub fn close_pip_window(app: &AppHandle) -> Result<Value, String> {
    if let Some(pip) = app.get_webview_window(PIP_WINDOW_LABEL) {
        pip.close().map_err(|e| e.to_string())?;
        let _ = app.emit("pip-window-closed", json!({}));
    }
    Ok(json!({ "ok": true, "open": false }))
}

/// Minimizes the PiP window if open.
pub fn minimize_pip_window(app: &AppHandle) -> Result<Value, String> {
    if let Some(pip) = app.get_webview_window(PIP_WINDOW_LABEL) {
        pip.minimize().map_err(|e| e.to_string())?;
    }
    Ok(json!({ "ok": true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pip_constants_point_to_pip_route() {
        assert_eq!(PIP_WINDOW_LABEL, "pip");
        assert!(PIP_WINDOW_URL.ends_with("#/pip"));
    }
}
