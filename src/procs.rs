//! Light queries about running processes: only names, and details just for the ones that matter.

use std::path::{Path, PathBuf};

#[cfg(windows)]
#[path = "procs/windows.rs"]
mod os;
#[cfg(not(windows))]
#[path = "procs/linux.rs"]
mod os;

pub struct Running {
    #[cfg(windows)]
    pub pid: u32,
    /// When the process started, in ms since 1970.
    pub start: i64,
    process: os::Process,
}

impl Running {
    /// Sleeps until the process ends, for `ms` at most. Returns `false` if there is no way to wait for it.
    pub fn wait(&self, ms: u32) -> bool {
        self.process.wait(ms)
    }
}

/// spice2x executables (there are a few variants), but not its settings program.
fn is_spice(name: &str) -> bool {
    name.starts_with("spice") && name.ends_with(".exe") && !matches!(name, "spicecfg.exe" | "spicetify.exe")
}

/// The game in this folder, if it is open. spice also runs other games, so the path has to match
/// whenever it can be read.
pub fn game(dir: &Path) -> Option<Running> {
    os::list(is_spice)?.into_iter().find_map(|(pid, _)| {
        let process = os::Process::open(pid);
        let folder: Option<PathBuf> = process.path().and_then(|p| Some(p.parent()?.to_path_buf()));
        if folder.is_some_and(|d| !os::same(&d, dir)) {
            return None;
        }
        let start = process.started().unwrap_or_else(|| chrono::Local::now().timestamp_millis());
        Some(Running {
            #[cfg(windows)]
            pid,
            start,
            process,
        })
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Busy {
    Game,
    Asphyxia,
    /// Could not find out: when in doubt, do not write.
    Unknown,
}

/// Is any program that uses the save open? Counts for any folder, to be safe.
pub fn save_in_use() -> Option<Busy> {
    let Some(v) = os::list(|n| is_spice(n) || n.contains("asphyxia")) else {
        return Some(Busy::Unknown);
    };
    if v.iter().any(|p| is_spice(&p.1)) {
        Some(Busy::Game)
    } else if v.is_empty() {
        None
    } else {
        Some(Busy::Asphyxia)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_itself_with_a_sane_start_time() {
        let me = std::process::id();
        let all = os::list(|_| true).unwrap();
        assert!(all.iter().any(|p| p.0 == me));
        let age = chrono::Local::now().timestamp_millis() - os::Process::open(me).started().unwrap();
        assert!((-2_000..600_000).contains(&age), "{age}");
    }

    #[test]
    fn only_spice_counts_as_the_game() {
        assert!(is_spice("spice64.exe") && is_spice("spice.exe"));
        assert!(!is_spice("spicecfg.exe") && !is_spice("spice-vdagent") && !is_spice("spicetify.exe"));
    }
}
