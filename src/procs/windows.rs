use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    WaitForSingleObject,
};

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Processes whose name (in lowercase) passes the filter. `None` if Windows refuses the query.
pub fn list(want: impl Fn(&str) -> bool) -> Option<Vec<(u32, String)>> {
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return None;
    }
    let snap = Owned(snap);
    let mut e: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut out = vec![];
    let mut more = unsafe { Process32FirstW(snap.0, &mut e) } != 0;
    while more {
        let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
        let name = String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase();
        if want(&name) {
            out.push((e.th32ProcessID, name));
        }
        more = unsafe { Process32NextW(snap.0, &mut e) } != 0;
    }
    Some(out)
}

/// An open process, or nothing if Windows did not allow opening it.
pub struct Process(Option<Owned>);

impl Process {
    pub fn open(pid: u32) -> Self {
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid) };
        Self((!h.is_null()).then_some(Owned(h)))
    }

    pub fn path(&self) -> Option<PathBuf> {
        let h = self.0.as_ref()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut n) } != 0;
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
    }

    pub fn started(&self) -> Option<i64> {
        let h = self.0.as_ref()?;
        let mut t: [FILETIME; 4] = unsafe { std::mem::zeroed() };
        let [a, b, c, d] = &mut t;
        if unsafe { GetProcessTimes(h.0, a, b, c, d) } == 0 {
            return None;
        }
        let ticks = ((t[0].dwHighDateTime as i64) << 32) | t[0].dwLowDateTime as i64;
        Some(ticks / 10_000 - 11_644_473_600_000)
    }

    pub fn wait(&self, ms: u32) -> bool {
        match &self.0 {
            Some(h) => {
                let r = unsafe { WaitForSingleObject(h.0, ms) };
                r == 0 || r == WAIT_TIMEOUT
            }
            None => false,
        }
    }
}

fn normal(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase()
}

pub fn same(a: &Path, b: &Path) -> bool {
    normal(a) == normal(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_its_own_path() {
        let p = Process::open(std::process::id()).path().unwrap();
        assert!(same(&p, &std::env::current_exe().unwrap()));
    }
}
