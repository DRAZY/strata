//! Choosing the graphics backend, and recovering from one that crashes at startup.
//!
//! A native driver crash (for example an access violation inside the Vulkan driver)
//! kills the process before Strata can log or show anything, so the app can't
//! catch it. Instead, each launch records the backend it is about to try in a
//! marker file. The marker is removed once the first frame has painted. If the
//! marker is still there at the next launch, the previous run died while starting
//! up on that backend, so "auto" skips it and tries the next one.

use std::path::{Path, PathBuf};

/// The file that names the backend being tried, while it's being tried.
const MARKER: &str = "gpu-launch.txt";

/// Windows' fallback order under "auto": the native API first, then the most compatible one.
#[cfg(windows)]
const AUTO_ORDER: &[&str] = &["dx12", "gl"];
/// Other platforms: wgpu's own default is the only sensible choice (Metal on macOS).
#[cfg(not(windows))]
const AUTO_ORDER: &[&str] = &["auto"];

/// The backend to use this launch, given the user's setting and any marker left
/// by a launch that died. A named backend is used as given, even if it crashed
/// before: the user asked for it.
pub fn choose(setting: &str, config: Option<&Path>) -> String {
    let setting = setting.trim().to_ascii_lowercase();
    if setting != "auto" {
        return setting;
    }
    let died_on = config.and_then(|dir| std::fs::read_to_string(marker(dir)).ok()).map(|s| s.trim().to_owned());
    pick_auto(died_on.as_deref())
}

/// "auto": the first backend in [`AUTO_ORDER`] that didn't die on the last launch.
fn pick_auto(died_on: Option<&str>) -> String {
    AUTO_ORDER
        .iter()
        .copied()
        .find(|b| died_on != Some(*b))
        .unwrap_or(AUTO_ORDER[AUTO_ORDER.len() - 1])
        .to_owned()
}

/// The wgpu backend set for a name from [`choose`]. Unknown names fall back to all backends.
pub fn backends(name: &str) -> eframe::wgpu::Backends {
    use eframe::wgpu::Backends;
    match name {
        "dx12" => Backends::DX12,
        "vulkan" => Backends::VULKAN,
        "gl" => Backends::GL,
        _ => Backends::all(),
    }
}

/// Record that `name` is being started. Best effort: a failure here only loses the crash guard.
pub fn mark_starting(config: Option<&Path>, name: &str) {
    if let Some(dir) = config {
        let _ = std::fs::write(marker(dir), name);
    }
}

/// Remove the marker once a frame has painted, so a later crash isn't blamed on this backend.
pub fn mark_running(config: Option<&Path>) {
    if let Some(dir) = config {
        let _ = std::fs::remove_file(marker(dir));
    }
}

fn marker(dir: &Path) -> PathBuf {
    dir.join(MARKER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_backend_is_used_as_given() {
        assert_eq!(choose("vulkan", None), "vulkan");
        assert_eq!(choose("  GL ", None), "gl");
    }

    #[test]
    fn auto_skips_the_backend_that_died_last_launch() {
        assert_eq!(pick_auto(None), AUTO_ORDER[0]);
        assert_eq!(pick_auto(Some(AUTO_ORDER[0])), AUTO_ORDER[AUTO_ORDER.len() - 1]);
    }

    #[test]
    fn an_unrelated_marker_does_not_change_auto() {
        assert_eq!(pick_auto(Some("nonsense")), AUTO_ORDER[0]);
    }

    #[test]
    fn the_marker_round_trips_and_clears() {
        let dir = std::env::temp_dir().join(format!("strata-gpu-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Launch 1 starts on the first backend, and dies before the first frame.
        mark_starting(Some(&dir), AUTO_ORDER[0]);
        // Launch 2 sees the leftover marker and skips that backend.
        assert_eq!(choose("auto", Some(&dir)), pick_auto(Some(AUTO_ORDER[0])));
        // A launch that paints clears the marker, so the next launch starts over.
        mark_running(Some(&dir));
        assert_eq!(choose("auto", Some(&dir)), pick_auto(None));
        assert!(!marker(&dir).exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}
