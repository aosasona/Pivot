#[cfg(target_os = "windows")]
use std::ffi::c_void;

/// Asks Windows 11's desktop compositor to keep Pivot's borderless window
/// square. The web frontend owns the title bar; the native resize shadow stays
/// enabled so the edge remains easy to grab.
#[cfg(target_os = "windows")]
pub fn square_corners(window: &tauri::WebviewWindow) -> Result<(), String> {
    use windows::Win32::{
        Foundation::HWND,
        Graphics::Dwm::{
            DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
            DwmSetWindowAttribute,
        },
    };

    let native_handle = window
        .hwnd()
        .map_err(|error| format!("Could not access the main window handle: {error}"))?;
    let native_handle = HWND(native_handle.0.cast());
    let preference = DWMWCP_DONOTROUND;

    // SAFETY: `native_handle` belongs to the live Tauri main window and the
    // attribute pointer remains valid for the duration of this synchronous call.
    unsafe {
        DwmSetWindowAttribute(
            native_handle,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&preference as *const DWM_WINDOW_CORNER_PREFERENCE).cast::<c_void>(),
            std::mem::size_of_val(&preference) as u32,
        )
    }
    .map_err(|error| format!("Windows could not disable rounded window corners: {error}"))
}
