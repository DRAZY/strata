//! Choosing the graphics backend, and recovering from one that crashes at startup.
//!
//! A native driver crash (for example an access violation inside the Vulkan driver)
//! kills the process before Strata can log or show anything, so the app can't
//! catch it. Instead, each launch records the backend it is about to try in a
//! marker file. The marker is removed once the first frame is on screen. If the
//! marker is still there at the next launch, the previous run died while starting
//! up on that backend. That is remembered in a second file, so "auto" skips the
//! backend on every launch until it works again or Strata is updated.

use std::path::{Path, PathBuf};

/// The file that names the backend being tried, while it's being tried.
const MARKER: &str = "gpu-launch.txt";
/// The Strata version, then the backends that died while starting under it, one per line.
const FAILED: &str = "gpu-failed.txt";

/// Windows' fallback order under "auto": the native API first, then the most compatible one.
#[cfg(windows)]
const AUTO_ORDER: &[&str] = &["dx12", "gl"];
/// Other platforms: wgpu's own default is the only sensible choice (Metal on macOS).
#[cfg(not(windows))]
const AUTO_ORDER: &[&str] = &["auto"];

/// The backend to use this launch, given the user's setting and the backends that
/// have died while starting. A named backend is used as given, even if it crashed
/// before: the user asked for it.
pub fn choose(setting: &str, config: Option<&Path>) -> String {
    choose_from(AUTO_ORDER, setting, config, env!("CARGO_PKG_VERSION"))
}

fn choose_from(order: &[&str], setting: &str, config: Option<&Path>, version: &str) -> String {
    let mut failed = config.map(|dir| read_failed(dir, version)).unwrap_or_default();
    // A marker still here means the last launch died on the backend it names.
    if let Some(dir) = config
        && let Ok(died_on) = std::fs::read_to_string(marker(dir))
    {
        let died_on = died_on.trim().to_owned();
        if !died_on.is_empty() && !failed.contains(&died_on) {
            failed.push(died_on);
            write_failed(dir, version, &failed);
        }
    }
    let setting = setting.trim().to_ascii_lowercase();
    if setting != "auto" {
        return setting;
    }
    if let Some(b) = order.iter().find(|b| !failed.iter().any(|f| f == *b)) {
        return (*b).to_owned();
    }
    // Every backend has died: forget that and start over from the first.
    if let Some(dir) = config {
        write_failed(dir, version, &[]);
    }
    order[0].to_owned()
}

/// The backends that died while starting under this version of Strata. A new
/// version tries them again: it, or a driver updated since, may have the fix.
fn read_failed(dir: &Path, version: &str) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join(FAILED)).unwrap_or_default();
    let mut lines = text.lines().map(str::trim);
    if lines.next() != Some(version) {
        return Vec::new();
    }
    lines.filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// Best effort, like the marker.
fn write_failed(dir: &Path, version: &str, failed: &[String]) {
    let _ = if failed.is_empty() {
        std::fs::remove_file(dir.join(FAILED))
    } else {
        std::fs::write(dir.join(FAILED), format!("{version}\n{}\n", failed.join("\n")))
    };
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

/// `name` has put a frame on screen: remove the marker, so a later crash isn't
/// blamed on it, and forget any earlier failure of `name` itself. Failures of
/// other backends are kept, so the next launch doesn't go back to them.
pub fn mark_running(config: Option<&Path>, name: &str) {
    mark_running_as(config, name, env!("CARGO_PKG_VERSION"));
}

fn mark_running_as(config: Option<&Path>, name: &str, version: &str) {
    if let Some(dir) = config {
        let _ = std::fs::remove_file(marker(dir));
        let mut failed = read_failed(dir, version);
        if failed.iter().any(|f| f == name) {
            failed.retain(|f| f != name);
            write_failed(dir, version, &failed);
        }
    }
}

fn marker(dir: &Path) -> PathBuf {
    dir.join(MARKER)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows' order, so these run the same on every platform.
    const ORDER: &[&str] = &["dx12", "gl"];

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("strata-gpu-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// One launch: what was picked. `works` says whether it reaches the screen.
        fn launch(&self, setting: &str, version: &str, works: bool) -> String {
            let dir = Some(self.0.as_path());
            let backend = choose_from(ORDER, setting, dir, version);
            mark_starting(dir, &backend);
            if works {
                mark_running_as(dir, &backend, version);
                assert!(!marker(&self.0).exists());
            }
            backend
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn a_named_backend_is_used_as_given() {
        assert_eq!(choose("vulkan", None), "vulkan");
        assert_eq!(choose("  GL ", None), "gl");
        let d = Dir::new("named");
        assert_eq!(d.launch("dx12", "1", false), "dx12");
        assert_eq!(d.launch("dx12", "1", false), "dx12");
    }

    #[test]
    fn auto_starts_with_the_first_backend() {
        assert_eq!(choose("auto", None), AUTO_ORDER[0]);
        let d = Dir::new("first");
        assert_eq!(d.launch("auto", "1", true), "dx12");
        assert_eq!(d.launch("auto", "1", true), "dx12");
    }

    #[test]
    fn auto_stays_off_a_backend_that_died() {
        let d = Dir::new("stays");
        assert_eq!(d.launch("auto", "1", false), "dx12");
        // Every later launch, not only the next one.
        for _ in 0..4 {
            assert_eq!(d.launch("auto", "1", true), "gl");
        }
    }

    #[test]
    fn a_new_version_tries_again() {
        let d = Dir::new("version");
        d.launch("auto", "1", false);
        assert_eq!(d.launch("auto", "1", true), "gl");
        assert_eq!(d.launch("auto", "2", false), "dx12");
        assert_eq!(d.launch("auto", "2", true), "gl");
        assert_eq!(d.launch("auto", "2", true), "gl");
    }

    #[test]
    fn a_backend_that_works_again_is_forgiven() {
        let d = Dir::new("forgiven");
        d.launch("auto", "1", false);
        assert_eq!(d.launch("auto", "1", true), "gl");
        // The user picks it by hand, say after a driver update.
        assert_eq!(d.launch("dx12", "1", true), "dx12");
        assert_eq!(d.launch("auto", "1", true), "dx12");
    }

    #[test]
    fn when_every_backend_died_auto_starts_over() {
        let d = Dir::new("all");
        assert_eq!(d.launch("auto", "1", false), "dx12");
        assert_eq!(d.launch("auto", "1", false), "gl");
        assert_eq!(d.launch("auto", "1", false), "dx12");
        assert_eq!(d.launch("auto", "1", true), "gl");
    }

    #[test]
    fn an_unrelated_marker_does_not_change_auto() {
        let d = Dir::new("unrelated");
        std::fs::write(marker(&d.0), "nonsense").unwrap();
        assert_eq!(d.launch("auto", "1", true), "dx12");
    }
}
