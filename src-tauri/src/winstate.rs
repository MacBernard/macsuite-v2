use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};

// The window remembers how the hotel last closed it: shut down minimized and
// the next launch opens minimized, shut down maximized (full screen) and it
// opens maximized again. Geometry is only captured while the window is in a
// normal state, because Windows reports placeholder coordinates while a
// window is minimized.

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default)]
struct WindowState {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    maximized: bool,
    minimized: bool,
    fullscreen: bool,
}

const STATE_FILE: &str = "window-state.json";

fn read_state(dir: &std::path::Path) -> Option<WindowState> {
    let bytes = std::fs::read(dir.join(STATE_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_state(dir: &std::path::Path, state: &WindowState) {
    let json = match serde_json::to_vec_pretty(state) {
        Ok(json) => json,
        Err(_) => return,
    };
    let target = dir.join(STATE_FILE);
    let tmp = dir.join(format!("{}.tmp", STATE_FILE));
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, &target);
    }
}

type LastGood = Arc<Mutex<Option<(f64, f64, f64, f64)>>>;

fn capture(window: &WebviewWindow, last_good: &LastGood) {
    if window.is_minimized().unwrap_or(true) {
        return;
    }
    if let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) {
        let mut guard = last_good.lock().unwrap();
        *guard = Some((
            pos.x as f64,
            pos.y as f64,
            size.width as f64,
            size.height as f64,
        ));
    }
}

pub fn restore(window: &WebviewWindow, dir: &std::path::Path) {
    let Some(state) = read_state(dir) else {
        return;
    };
    // Normal geometry applies whenever the window was not maximized or full
    // screen, so a window closed minimized also comes back with its last
    // normal placement when it is un-minimized.
    if !state.maximized && !state.fullscreen && state.width > 0.0 && state.height > 0.0 {
        let _ = window.set_size(PhysicalSize::new(
            state.width.round() as u32,
            state.height.round() as u32,
        ));
        let _ = window.set_position(PhysicalPosition::new(
            state.x.round() as i32,
            state.y.round() as i32,
        ));
    }
    if state.fullscreen {
        let _ = window.set_fullscreen(true);
    } else if state.maximized {
        let _ = window.maximize();
    }
    if state.minimized {
        let _ = window.minimize();
    }
}

pub fn track(window: &WebviewWindow, dir: std::path::PathBuf) {
    let last_good: LastGood = Arc::new(Mutex::new(None));
    capture(window, &last_good);
    let tracked = Arc::clone(&last_good);
    let watched = window.clone();
    let state_dir = dir;
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => capture(&watched, &tracked),
        WindowEvent::CloseRequested { .. } => {
            let minimized = watched.is_minimized().unwrap_or(false);
            let maximized = watched.is_maximized().unwrap_or(false);
            let fullscreen = watched.is_fullscreen().unwrap_or(false);
            let guard = tracked.lock().unwrap();
            let state = match *guard {
                Some((x, y, width, height)) => WindowState {
                    x,
                    y,
                    width,
                    height,
                    maximized,
                    minimized,
                    fullscreen,
                },
                None => WindowState {
                    maximized,
                    minimized,
                    fullscreen,
                    ..WindowState::default()
                },
            };
            drop(guard);
            write_state(&state_dir, &state);
        }
        _ => {}
    });
}
