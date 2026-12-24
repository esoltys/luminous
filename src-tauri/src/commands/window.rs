// Luminous Music Player — Window & Miniplayer Commands
//
// Per-mode (miniplayer vs. full player) geometry memory is only attempted
// where reading a window's position back is actually reliable. Wayland's
// protocol doesn't expose a window's absolute screen position to the
// client at all, so `outer_position()`/`inner_position()` are permanently
// stuck at (0,0) there — confirmed in tao's GTK backend, where both are
// driven by GDK's `frame_extents()`, which Wayland can't populate. This
// affects any Tauri app equally, including the official
// `tauri-plugin-window-state` (it calls the same API) — that plugin is
// still registered in lib.rs for cross-*restart* geometry persistence
// (which degrades gracefully to a no-op on Wayland, same limitation), but
// can't express "two geometries for one window depending on app mode",
// which is what this file's per-mode memory is for.
//
// `geometry_capture_supported()` reports whether this session can reliably
// read geometry back (false only for Linux-under-Wayland); the frontend
// gates its debounced resize/move capture on this. When unsupported, or
// before any geometry has been captured yet, enter/exit_miniplayer_mode
// fall back to fixed defaults.
//
// Size in particular also needs the caller-independent `settle_size` retry:
// GTK recalculates frame extents asynchronously after `set_decorations()`
// and can overwrite an explicit `set_size()` call with a fixed offset
// shortly after it lands (measured via diagnostic logging: -90 logical px
// on both axes undecorating, +180 width / +228 height redecorating, on
// Linux/GTK). Polling after the initial apply and reapplying the target
// until it actually sticks absorbs whatever offset or timing that
// recalculation introduces, regardless of whether the target is a fixed
// default or a remembered custom size.
const MINIPLAYER_WIDTH: f64 = 300.0;
const MINIPLAYER_HEIGHT: f64 = 360.0;
const FULL_PLAYER_WIDTH: f64 = 1280.0;
const FULL_PLAYER_HEIGHT: f64 = 800.0;

const SETTLE_CHECK_INTERVAL_MS: u64 = 120;
const SETTLE_MAX_CHECKS: u32 = 8;
const SETTLE_REQUIRED_STABLE_HITS: u32 = 2;

use std::time::Duration;
use tauri::{Manager, WebviewWindow};
use tauri_plugin_positioner::{Position, WindowExt};

/// Lets the frontend mark a remote-devtools debug session or a Store test
/// flight in the window title, so it isn't mistaken for a normal instance — the WebView2/WRY
/// native title tracks `document.title`, so this can't be set once from the
/// Rust side in `setup()`: the page's own `<title>` in `app.html` wins the
/// race once it finishes loading.
#[tauri::command]
pub fn window_app_name() -> &'static str {
    crate::window_app_name()
}

/// Whether `LUMINOUS_SKIP_FIRST_RUN` asks this run to hide the first-launch
/// surfaces. The frontend stores check it instead of recording anything in the
/// profile, so the next normal launch still shows them.
#[tauri::command]
pub fn first_run_skipped() -> bool {
    crate::first_run_skipped()
}

/// Whether the webview renders with GPU compositing. False only for WebKitGTK
/// with its GPU rendering disabled by the user (see
/// `LINUX_WEBKITGTK_RENDERING_ENV_VARS` in lib.rs). There, backdrop-filter
/// and 3D transforms don't render, and View Transitions segfault the app, so
/// the frontend swaps in opaque/flat fallbacks; everywhere else, Linux and
/// Windows share the same styling.
#[tauri::command]
pub fn webview_gpu_compositing() -> bool {
    !crate::webkitgtk_gpu_rendering_disabled()
}

#[tauri::command]
pub fn geometry_capture_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var("WAYLAND_DISPLAY").is_err()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

async fn settle_size(window: &WebviewWindow, target_w: f64, target_h: f64) {
    let mut stable_hits = 0;
    for _ in 0..SETTLE_MAX_CHECKS {
        tokio::time::sleep(Duration::from_millis(SETTLE_CHECK_INTERVAL_MS)).await;
        let scale = window.scale_factor().unwrap_or(1.0);
        let matches = match window.inner_size() {
            Ok(size) => {
                let w = (size.width as f64 / scale).round();
                let h = (size.height as f64 / scale).round();
                (w - target_w).abs() < 1.0 && (h - target_h).abs() < 1.0
            }
            Err(_) => false,
        };
        if matches {
            stable_hits += 1;
            if stable_hits >= SETTLE_REQUIRED_STABLE_HITS {
                break;
            }
        } else {
            stable_hits = 0;
            let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize {
                width: target_w,
                height: target_h,
            }));
        }
    }
}

/// Per-mode geometry defaults and behavior that differ between the
/// miniplayer and the full player — everything else about applying a mode
/// (clamping, positioning fallback, the GTK settle-retry) is shared.
struct WindowModeSpec {
    decorations: bool,
    always_on_top: bool,
    min_size: (f64, f64),
    default_size: (f64, f64),
    min_clamp: (f64, f64),
    // `Position` implements neither `Copy` nor `Clone`, so it can't sit
    // directly in a spec reused across calls — a zero-arg constructor does.
    fallback_position: fn() -> Position,
}

const MINIPLAYER_MODE: WindowModeSpec = WindowModeSpec {
    decorations: false,
    always_on_top: true,
    min_size: (200.0, 200.0),
    default_size: (MINIPLAYER_WIDTH, MINIPLAYER_HEIGHT),
    min_clamp: (200.0, 200.0),
    fallback_position: || Position::TopRight,
};

const FULL_PLAYER_MODE: WindowModeSpec = WindowModeSpec {
    decorations: true,
    always_on_top: false,
    min_size: (320.0, 64.0),
    default_size: (FULL_PLAYER_WIDTH, FULL_PLAYER_HEIGHT),
    min_clamp: (320.0, 64.0),
    fallback_position: || Position::Center,
};

async fn apply_window_mode(
    window: WebviewWindow,
    spec: &WindowModeSpec,
    width: Option<f64>,
    height: Option<f64>,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<(), String> {
    let target_w = width
        .unwrap_or(spec.default_size.0)
        .round()
        .max(spec.min_clamp.0);
    let target_h = height
        .unwrap_or(spec.default_size.1)
        .round()
        .max(spec.min_clamp.1);

    let _ = window.set_decorations(spec.decorations);
    let _ = window.set_always_on_top(spec.always_on_top);
    let _ = window.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize {
        width: spec.min_size.0,
        height: spec.min_size.1,
    })));
    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize {
        width: target_w,
        height: target_h,
    }));
    if let (Some(px), Some(py)) = (x, y) {
        let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition {
            x: px,
            y: py,
        }));
    } else {
        let _ = window.move_window((spec.fallback_position)());
    }

    settle_size(&window, target_w, target_h).await;

    Ok(())
}

#[tauri::command]
pub async fn enter_miniplayer_mode(
    window: WebviewWindow,
    width: Option<f64>,
    height: Option<f64>,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<(), String> {
    apply_window_mode(window, &MINIPLAYER_MODE, width, height, x, y).await
}

#[tauri::command]
pub async fn exit_miniplayer_mode(
    window: WebviewWindow,
    width: Option<f64>,
    height: Option<f64>,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<(), String> {
    apply_window_mode(window, &FULL_PLAYER_MODE, width, height, x, y).await
}

#[tauri::command]
pub async fn move_window_to_preset(window: WebviewWindow, position: String) -> Result<(), String> {
    let pos = match position.as_str() {
        "TopLeft" => Position::TopLeft,
        "TopRight" => Position::TopRight,
        "BottomLeft" => Position::BottomLeft,
        "BottomRight" => Position::BottomRight,
        "TopCenter" => Position::TopCenter,
        "BottomCenter" => Position::BottomCenter,
        "LeftCenter" => Position::LeftCenter,
        "RightCenter" => Position::RightCenter,
        "Center" => Position::Center,
        _ => Position::TopRight,
    };
    window.move_window(pos).map_err(|e| e.to_string())
}

/// Queries the unscaled display DPI scale factor for the monitor hosting the main window.
#[tauri::command]
pub async fn get_window_scale(window: WebviewWindow) -> Result<f64, String> {
    window.scale_factor().map_err(|e| e.to_string())
}

/// Resizes the window to the requested dimensions (width, height) in physical pixels.
/// By default, width and height specify the total outer window dimensions for accurate
/// screenshot matching. If `inner` is true, decoration offsets are added so the inner
/// webview client area receives the target dimensions.
///
/// Designed for automated capture scenes and screenshots where consistent pixel dimensions
/// independent of host display scaling are required. Retries settle gently to avoid oscillation
/// if the OS window manager asynchronously recalculates frame extents.
/// If `scale` is omitted, it defaults to the host monitor's native scale factor (zoom = 1.0).
#[tauri::command]
pub async fn set_window_size(
    window: WebviewWindow,
    width: Option<f64>,
    height: Option<f64>,
    scale: Option<f64>,
    inner: Option<bool>,
) -> Result<(), String> {
    let scale_factor = window.scale_factor().unwrap_or(1.0);

    let target_scale = scale.unwrap_or(scale_factor);
    if target_scale > 0.0 {
        let zoom = target_scale / scale_factor;
        let _ = window.set_zoom(zoom);
    }

    if width.is_some() || height.is_some() {
        let is_inner = inner.unwrap_or(false);
        let current_outer = window.outer_size().unwrap_or(tauri::PhysicalSize {
            width: (FULL_PLAYER_WIDTH * scale_factor) as u32,
            height: (FULL_PLAYER_HEIGHT * scale_factor) as u32,
        });

        let target_w = width
            .map(|w| w.round().max(200.0) as u32)
            .unwrap_or(current_outer.width);
        let target_h = height
            .map(|h| h.round().max(100.0) as u32)
            .unwrap_or(current_outer.height);

        let (outer_w, outer_h) = if is_inner {
            // Caller explicitly requested inner content dimensions; add decoration offsets
            let (dec_w, dec_h) = if window.is_decorated().unwrap_or(true) {
                if let (Ok(outer), Ok(inner_sz)) = (window.outer_size(), window.inner_size()) {
                    let dw = outer.width.saturating_sub(inner_sz.width);
                    let dh = outer.height.saturating_sub(inner_sz.height);
                    let dw = if dw <= 180 { dw } else { 0 };
                    let dh = if dh <= 180 { dh } else { 0 };
                    (dw, dh)
                } else {
                    (0, 0)
                }
            } else {
                (0, 0)
            };
            (
                target_w.saturating_add(dec_w),
                target_h.saturating_add(dec_h),
            )
        } else {
            // By default, target width and height specify the total outer window dimensions
            (target_w, target_h)
        };

        let _ = window.set_size(tauri::Size::Physical(tauri::PhysicalSize {
            width: outer_w,
            height: outer_h,
        }));

        let settle_target_w = if is_inner { target_w } else { outer_w };
        let settle_target_h = if is_inner { target_h } else { outer_h };
        settle_capture_size(&window, settle_target_w, settle_target_h, is_inner).await;
    }

    Ok(())
}

async fn settle_capture_size(window: &WebviewWindow, target_w: u32, target_h: u32, is_inner: bool) {
    let mut prev_size: Option<(u32, u32)> = None;
    let mut stable_hits = 0;

    for _ in 0..SETTLE_MAX_CHECKS {
        tokio::time::sleep(Duration::from_millis(SETTLE_CHECK_INTERVAL_MS)).await;
        let size_res = if is_inner {
            window.inner_size()
        } else {
            window.outer_size()
        };
        if let Ok(size) = size_res {
            let cur_w = size.width;
            let cur_h = size.height;

            // If measured size matches target within 2px tolerance, settled!
            if (cur_w as i32 - target_w as i32).abs() <= 2
                && (cur_h as i32 - target_h as i32).abs() <= 2
            {
                break;
            }

            // If the size is no longer changing (e.g. OS WM clamped or fixed decoration delta),
            // stop polling after 2 stable readings rather than fighting the window manager.
            if let Some((pw, ph)) = prev_size {
                if (cur_w as i32 - pw as i32).abs() <= 1 && (cur_h as i32 - ph as i32).abs() <= 1 {
                    stable_hits += 1;
                    if stable_hits >= SETTLE_REQUIRED_STABLE_HITS {
                        break;
                    }
                } else {
                    stable_hits = 0;
                }
            }
            prev_size = Some((cur_w, cur_h));
        }
    }
}

/// True if `(width, height, x, y)` looks like a minimized-window placeholder
/// rather than real geometry — either a 0x0 size, or Win32's offscreen
/// minimized coordinates (around -32000). A pure function of the already-
/// scaled values, factored out of `get_window_geometry` so the boundary
/// logic is unit-testable without a live `WebviewWindow`.
///
/// Regression test for #441/#442: before this check existed,
/// `get_window_geometry` happily returned the placeholder geometry for a
/// minimized window, and the frontend restored the window to that
/// placeholder (0x0, or offscreen at -32000) on next launch — a
/// completely blank, invisible app the user had no way to recover without
/// external tooling.
fn is_placeholder_minimized_geometry(
    width: f64,
    height: f64,
    x: Option<f64>,
    y: Option<f64>,
) -> bool {
    width <= 0.0
        || height <= 0.0
        || x.is_some_and(|coord| coord <= -10000.0)
        || y.is_some_and(|coord| coord <= -10000.0)
}

#[tauri::command]
pub async fn get_window_geometry(window: WebviewWindow) -> Result<serde_json::Value, String> {
    if window.is_minimized().unwrap_or(false) {
        return Ok(serde_json::Value::Null);
    }

    let size = window.inner_size().map_err(|e| e.to_string())?;
    let pos = window.outer_position().ok();
    let scale_factor = window.scale_factor().unwrap_or(1.0);

    let width = (size.width as f64 / scale_factor).round();
    let height = (size.height as f64 / scale_factor).round();
    let (x, y) = match pos {
        Some(p) => (
            Some((p.x as f64 / scale_factor).round()),
            Some((p.y as f64 / scale_factor).round()),
        ),
        None => (None, None),
    };

    // Ignore placeholder minimized sizes (0x0) or Win32 offscreen minimized coordinates (-32000)
    if is_placeholder_minimized_geometry(width, height, x, y) {
        return Ok(serde_json::Value::Null);
    }

    Ok(serde_json::json!({
        "width": width,
        "height": height,
        "x": x,
        "y": y
    }))
}

#[tauri::command]
pub async fn start_window_drag(window: WebviewWindow) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn start_window_resize(
    window: WebviewWindow,
    direction: Option<String>,
) -> Result<(), String> {
    let dir = match direction.as_deref() {
        Some("north") => tauri_runtime::ResizeDirection::North,
        Some("south") => tauri_runtime::ResizeDirection::South,
        Some("east") => tauri_runtime::ResizeDirection::East,
        Some("west") => tauri_runtime::ResizeDirection::West,
        Some("north-east") => tauri_runtime::ResizeDirection::NorthEast,
        Some("north-west") => tauri_runtime::ResizeDirection::NorthWest,
        Some("south-east") => tauri_runtime::ResizeDirection::SouthEast,
        Some("south-west") => tauri_runtime::ResizeDirection::SouthWest,
        _ => return window.start_dragging().map_err(|e| e.to_string()),
    };
    // `start_resize_dragging` lives on the lower-level `Window`, not on
    // `WebviewWindow` (which only wraps `start_dragging`), so fetch it via
    // `Manager::get_window`.
    let inner = Manager::get_window(&window, window.label())
        .ok_or_else(|| "window not found".to_string())?;
    inner.start_resize_dragging(dir).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normal_geometry_is_not_a_placeholder() {
        assert!(!is_placeholder_minimized_geometry(
            1024.0,
            768.0,
            Some(100.0),
            Some(50.0)
        ));
    }

    #[test]
    fn test_normal_geometry_with_no_position_is_not_a_placeholder() {
        // outer_position() can legitimately fail/be unavailable (e.g. under
        // Wayland) independent of minimized state — None coordinates alone
        // must not be treated as a placeholder.
        assert!(!is_placeholder_minimized_geometry(
            1024.0, 768.0, None, None
        ));
    }

    #[test]
    fn test_zero_size_is_a_placeholder() {
        assert!(is_placeholder_minimized_geometry(
            0.0,
            0.0,
            Some(100.0),
            Some(50.0)
        ));
    }

    #[test]
    fn test_win32_offscreen_minimized_coordinates_are_a_placeholder() {
        // Win32 parks minimized windows at (-32000, -32000).
        assert!(is_placeholder_minimized_geometry(
            160.0,
            28.0,
            Some(-32000.0),
            Some(-32000.0)
        ));
    }

    #[test]
    fn test_negative_but_onscreen_coordinates_are_not_a_placeholder() {
        // A window can legitimately sit partly off a monitor's top-left edge
        // (e.g. a multi-monitor setup) without being minimized — only the
        // extreme Win32 offscreen-parking coordinates should trip this.
        assert!(!is_placeholder_minimized_geometry(
            1024.0,
            768.0,
            Some(-50.0),
            Some(-20.0)
        ));
    }
}
