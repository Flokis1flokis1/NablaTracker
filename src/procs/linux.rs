//! On Linux the game runs through Wine or Proton. Its process is a Linux process like any other, with
//! the name of the Windows program, so everything needed is in `/proc`.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Last part of a Linux or Windows path, in lowercase.
fn base(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_lowercase()
}

fn args(pid: u32) -> Vec<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    raw.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect()
}

/// The program this command line runs: skips the Wine loader when it comes first.
fn program(args: &[String]) -> Option<&String> {
    let first = args.first()?;
    if base(first).starts_with("wine") { args.get(1).or(Some(first)) } else { Some(first) }
}

/// State and start time (in clock ticks since boot) of a process.
fn stat(pid: u32) -> Option<(char, u64)> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name comes in parentheses and may contain spaces and parentheses.
    let mut rest = s[s.rfind(')')? + 1..].split_whitespace();
    let state = rest.next()?.chars().next()?;
    Some((state, rest.nth(18)?.parse().ok()?))
}

/// Processes whose name (in lowercase) passes the filter. `None` if `/proc` cannot be read.
pub fn list(want: impl Fn(&str) -> bool) -> Option<Vec<(u32, String)>> {
    let mut out = vec![];
    let mut any = false;
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        // The short name is cut at 15 characters and can be changed by the program itself.
        let Ok(comm) = std::fs::read_to_string(e.path().join("comm")) else { continue };
        any = true;
        let names = [Some(comm.trim().to_lowercase()), program(&args(pid)).map(|p| base(p))];
        if let Some(name) = names.into_iter().flatten().find(|n| want(n))
            && stat(pid).is_some_and(|s| !matches!(s.0, 'Z' | 'X'))
        {
            out.push((pid, name));
        }
    }
    any.then_some(out)
}

/// Where a Windows path is on the Linux side, given the Wine prefix.
fn unix_path(win: &str, prefix: &Path) -> Option<PathBuf> {
    let (drive, rest) = win.split_once(':')?;
    if drive.len() != 1 || !rest.starts_with(['\\', '/']) {
        return None;
    }
    let drive = drive.to_lowercase();
    let link = prefix.join("dosdevices").join(format!("{drive}:"));
    let root = if link.exists() { link } else if drive == "z" { PathBuf::from("/") } else { return None };
    Some(root.join(rest.replace('\\', "/").trim_start_matches('/')))
}

pub struct Process {
    pid: u32,
    ticks: Option<u64>,
}

impl Process {
    pub fn open(pid: u32) -> Self {
        Self { pid, ticks: stat(pid).map(|s| s.1) }
    }

    /// Linux path of the Windows program, or `None` when there is no way to be sure.
    pub fn path(&self) -> Option<PathBuf> {
        let proc = PathBuf::from(format!("/proc/{}", self.pid));
        let args = args(self.pid);
        let program = program(&args)?;
        let name = base(program);

        // Wine maps the program file, and then the kernel knows exactly where it is.
        if let Ok(maps) = std::fs::read(proc.join("maps")) {
            for line in maps.split(|b| *b == b'\n') {
                let Some(at) = line.iter().position(|b| *b == b'/') else { continue };
                let path = Path::new(OsStr::from_bytes(&line[at..]));
                if path.file_name().is_some_and(|f| f.to_string_lossy().to_lowercase() == name) {
                    return Some(path.to_path_buf());
                }
            }
        }
        let env = std::fs::read(proc.join("environ")).unwrap_or_default();
        let var = |key: &str| {
            env.split(|b| *b == 0).find_map(|v| Some(PathBuf::from(OsStr::from_bytes(v.strip_prefix(key.as_bytes())?))))
        };
        let prefix = var("WINEPREFIX=").or_else(|| Some(var("HOME=")?.join(".wine"))).unwrap_or_default();
        let path = unix_path(program, &prefix)
            .or_else(|| Some(std::fs::read_link(proc.join("cwd")).ok()?.join(program.replace('\\', "/"))))?;
        path.is_file().then_some(path)
    }

    pub fn started(&self) -> Option<i64> {
        let s = std::fs::read_to_string("/proc/stat").ok()?;
        let boot: i64 = s.lines().find_map(|l| l.strip_prefix("btime "))?.trim().parse().ok()?;
        // The kernel always reports these times in hundredths of a second.
        Some(boot * 1000 + self.ticks? as i64 * 10)
    }

    pub fn wait(&self, ms: u32) -> bool {
        let end = Instant::now() + Duration::from_millis(ms as u64);
        while Instant::now() < end {
            // The start time tells whether the number was reused by another process.
            match stat(self.pid) {
                Some((state, ticks)) if Some(ticks) == self.ticks && !matches!(state, 'Z' | 'X') => {}
                _ => break,
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        true
    }
}

pub fn same(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    real(a) == real(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths_from_wine() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(base(program(&v(&["Z:\\games\\sdvx\\Spice64.exe", "-w"])).unwrap()), "spice64.exe");
        assert_eq!(base(program(&v(&["/usr/bin/wine64-preloader", "spice64.exe"])).unwrap()), "spice64.exe");
        assert_eq!(base(program(&v(&["/opt/asphyxia-core"])).unwrap()), "asphyxia-core");
        let none = Path::new("/nonexistent");
        assert_eq!(unix_path("Z:\\games\\sdvx\\spice64.exe", none), Some("/games/sdvx/spice64.exe".into()));
        assert_eq!(unix_path("D:\\sdvx\\spice64.exe", none), None);
        assert_eq!(unix_path("spice64.exe", none), None);
    }

    /// A program with the game's name is found only for its own folder, and its end is noticed.
    #[test]
    fn follows_a_program_from_start_to_end() {
        let d = std::env::temp_dir().join(format!("nabla procs {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("spice64.exe");
        // Shells and `sleep` may be multi-call programs that look at their own name: use this test itself.
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let mut child =
            std::process::Command::new(&exe).args(["--ignored", "--exact", "procs::os::tests::sleeper"]).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let run = crate::procs::game(&d).expect("not found");
        assert!(crate::procs::game(Path::new("/usr")).is_none());
        assert_eq!(crate::procs::save_in_use(), Some(crate::procs::Busy::Game));
        assert!((chrono::Local::now().timestamp_millis() - run.start).abs() < 5_000);
        let t = Instant::now();
        assert!(run.wait(20_000));
        assert!(t.elapsed() < Duration::from_secs(10));
        child.wait().unwrap();
        assert!(crate::procs::game(&d).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    #[ignore = "started by the test above"]
    fn sleeper() {
        std::thread::sleep(Duration::from_secs(3));
    }
}
