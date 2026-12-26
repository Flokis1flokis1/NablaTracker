use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_VM_READ};

pub type Pipe = File;

pub fn connect() -> io::Result<Pipe> {
    let mut last = io::ErrorKind::NotFound.into();
    // Tests talk to a pretend Discord.
    let name = std::env::var("NABLA_DISCORD_PIPE").ok().filter(|_| cfg!(feature = "shots"));
    let name = name.as_deref().unwrap_or("discord-ipc");
    for n in 0..10 {
        match OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\{name}-{n}")) {
            Ok(f) => return Ok(f),
            Err(e) => last = e,
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, last))
}

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

/// Where the game's main module is in memory and on disk.
fn module(pid: u32) -> Option<(usize, PathBuf)> {
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid) };
    if snap == INVALID_HANDLE_VALUE {
        return None;
    }
    let snap = Owned(snap);
    let mut e: MODULEENTRY32W = unsafe { std::mem::zeroed() };
    e.dwSize = size_of::<MODULEENTRY32W>() as u32;
    let mut more = unsafe { Module32FirstW(snap.0, &mut e) } != 0;
    while more {
        if wide(&e.szModule).eq_ignore_ascii_case("soundvoltex.dll") {
            return Some((e.modBaseAddr as usize, PathBuf::from(wide(&e.szExePath))));
        }
        more = unsafe { Module32NextW(snap.0, &mut e) } != 0;
    }
    None
}

fn u32_at(dll: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_le_bytes(dll.get(o..o + 4)?.try_into().ok()?) as usize)
}

fn u64_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?) as usize)
}

/// Address in memory, size in memory, position in the file and size in the file of each section.
fn sections(dll: &[u8]) -> Option<Vec<(usize, usize, usize, usize)>> {
    let u16_at = |o: usize| Some(u16::from_le_bytes(dll.get(o..o + 2)?.try_into().ok()?) as usize);
    let pe = u32_at(dll, 0x3c)?;
    let first = pe + 24 + u16_at(pe + 20)?;
    let one = |s: usize| Some((u32_at(dll, s + 12)?, u32_at(dll, s + 8)?, u32_at(dll, s + 20)?, u32_at(dll, s + 16)?));
    (0..u16_at(pe + 6)?).map(|i| one(first + i * 40)).collect()
}

/// Kinds of object between a fixed address of the game and the song under the cursor.
const KINDS: [&str; 5] = [
    "CAppMainFlow",
    "CProcessDispatcher",
    "CMusicSelectScene",
    "CMusicList@MusicSelectComponent",
    "CMusicPanel@MusicSelectComponent",
];
/// Where a panel of the list keeps the song and the difficulty.
const PANEL: usize = 0x120;

/// How objects of each kind start in memory, as offsets in the module, and the sections with data
/// that changes. The names of the kinds are in the module, so this too survives updates.
fn kinds(dll: &[u8]) -> Option<([usize; 5], Vec<(usize, usize)>)> {
    let sections = sections(dll)?;
    let pe = u32_at(dll, 0x3c)?;
    let image = u64_at(dll, pe + 48)?;
    let to_mem = |at: usize| sections.iter().find(|s| (s.2..s.2 + s.3).contains(&at)).map(|s| at - s.2 + s.0);
    let mut out = [0; 5];
    for (name, out) in KINDS.iter().zip(&mut out) {
        let name = format!(".?AV{name}@@\0");
        let kind = to_mem(memmem(dll, name.as_bytes(), 0)?)?.checked_sub(16)?;
        // The description of the whole object, which knows its own address, and who points to it.
        let mut from = 0;
        let about = loop {
            let at = memmem(dll, &(kind as u32).to_le_bytes(), from)?;
            from = at + 1;
            let Some(start) = at.checked_sub(12) else { continue };
            if u32_at(dll, start) == Some(1) && u32_at(dll, start + 4) == Some(0) && u32_at(dll, start + 20) == to_mem(start) {
                break to_mem(start)?;
            }
        };
        *out = to_mem(memmem(dll, &((image + about) as u64).to_le_bytes(), 0)? + 8)?;
    }
    let first = pe + 24 + u32_at(dll, pe + 20)? % 0x10000;
    let writable = |i: usize| u32_at(dll, first + i * 40 + 36).is_some_and(|f| f & 0x8000_0000 != 0);
    let data = sections.iter().enumerate().filter(|(i, _)| writable(*i)).map(|(_, s)| (s.0, s.1)).collect();
    Some((out, data))
}

fn memmem(all: &[u8], what: &[u8], from: usize) -> Option<usize> {
    let first = what[0];
    let mut at = from;
    loop {
        at += all.get(at..)?.iter().position(|b| *b == first)?;
        if all[at..].starts_with(what) {
            return Some(at);
        }
        at += 1;
    }
}

/// Where, inside the details of the song being played, its chart path is.
const PATH: usize = 0x100;

/// Offsets, in the module, of the path of the chart being played: some modes have their own. The game loads every difficulty of a
/// song, but keeps apart the details of the one that was chosen. They are found through the code that
/// fills them, since they move with every update of the game.
fn locate(dll: &[u8]) -> Option<Vec<usize>> {
    let sections = sections(dll)?;
    let format = b"\0%s/%04d_%s/%04d_%s_%s.vox\0";
    let at = dll.windows(format.len()).position(|w| w == format)? + 1;
    let s = sections.iter().find(|s| (s.2..s.2 + s.3).contains(&at))?;
    let wanted = at - s.2 + s.0;

    let &(base, _, start, len) = sections.first()?;
    let code = dll.get(start..start + len)?;
    // Addresses are relative to the end of the instruction.
    let target = |disp: usize| {
        let d = i32::from_le_bytes(code.get(disp..disp + 4)?.try_into().ok()?);
        (base + disp + 4).checked_add_signed(d as isize)
    };
    // `lea reg, [address]`
    let lea = |i: usize, reg: u8| if code.get(i..i + 3)? == [0x48, 0x8d, reg] { target(i + 3) } else { None };
    // The function that writes chart paths, and then who calls it.
    let writer = base + (0..code.len()).find(|&i| lea(i, 0x15) == Some(wanted))?;
    let calls = (0..code.len()).filter(|&i| code[i] == 0xe8 && target(i + 1).is_some_and(|t| (writer - 0x100..writer).contains(&t)));
    // The ones that start a song fill the details, which have a fixed address, and return them.
    let found = calls.filter_map(|call| {
        let filled = (call..call + 0x80).find_map(|i| lea(i, 0x0d))?;
        let returned = (call..call + 0x200).any(|i| lea(i, 0x05) == Some(filled));
        let data = sections[1..].iter().any(|s| (s.0..s.0 + s.1).contains(&filled));
        (returned && data).then_some(filled + PATH)
    });
    Some(found.collect()).filter(|f: &Vec<usize>| !f.is_empty())
}

fn open_dll(dll: &Path) -> Option<memmap2::Mmap> {
    unsafe { memmap2::Mmap::map(&File::open(dll).ok()?) }.ok()
}

/// The way to the song under the cursor in the song list.
struct Menu {
    kinds: [usize; 5],
    /// Data of the module, where the way starts.
    data: Vec<(usize, usize)>,
    root: Option<usize>,
    next: Instant,
}

impl Menu {
    fn new(base: usize, dll: &[u8]) -> Option<Self> {
        let (kinds, data) = kinds(dll)?;
        let data = data.into_iter().map(|d| (base + d.0, d.1)).collect();
        Some(Self { kinds: kinds.map(|k| base + k), data, root: None, next: Instant::now() })
    }

    /// First object of a kind among the ones that this piece of memory points to.
    fn child(&self, game: &Owned, at: usize, len: usize, kind: usize) -> Option<usize> {
        words(&bytes(game, at, len)?).map(|w| w.1).find(|&p| word(game, p) == Some(self.kinds[kind]))
    }

    fn root(&mut self, game: &Owned) -> Option<usize> {
        let is_flow = |at: usize| word(game, at).filter(|&f| word(game, f) == Some(self.kinds[0]));
        if let Some(flow) = self.root.and_then(is_flow) {
            return Some(flow);
        }
        if Instant::now() < self.next {
            return None;
        }
        self.next = Instant::now() + Duration::from_secs(5);
        for &(start, len) in &self.data {
            let own = start..start + len;
            // A page at a time: there may be some that cannot be read.
            for at in (start..start + len).step_by(4096) {
                let Some(page) = bytes(game, at, 4096.min(start + len - at)) else { continue };
                let found = words(&page).find(|w| !own.contains(&w.1) && word(game, w.1) == Some(self.kinds[0]));
                if let Some((o, flow)) = found {
                    self.root = Some(at + o);
                    return Some(flow);
                }
            }
        }
        None
    }

    /// Song and difficulty under the cursor. Nothing on a folder.
    fn selected(&mut self, game: &Owned) -> Option<(u32, u8)> {
        let flow = self.root(game)?;
        let dispatcher = self.child(game, flow, 0x80, 1)?;
        // The dispatcher keeps lists; one of them has the scenes that are open.
        let lists = word(game, dispatcher + 0x10)?;
        let scene = words(&bytes(game, lists, 0x50)?).find_map(|(_, list)| {
            let ends = bytes(game, list, 16)?;
            let (from, to) = (u64_at(&ends, 0)?, u64_at(&ends, 8)?);
            let len = to.checked_sub(from).filter(|n| (8..=0x1000).contains(n))?;
            self.child(game, from, len, 2)
        })?;
        let list = self.child(game, scene, 0x400, 3)?;
        // The panel under the cursor is always the first one.
        let panel = self.child(game, list, 0x100, 4)?;
        let b = bytes(game, panel + PANEL, 8)?;
        let (song, slot) = (u32_at(&b, 0)?, u32_at(&b, 4)?);
        ((1..100_000).contains(&song) && slot < 6).then_some((song as u32, slot as u8))
    }
}

/// What a piece of memory points to, and where in it.
fn words(b: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let all = b.chunks_exact(8).enumerate().map(|(i, w)| (i * 8, u64::from_le_bytes(w.try_into().unwrap()) as usize));
    all.filter(|w| w.1 % 8 == 0 && (0x10000..0x7fff_ffff_0000).contains(&w.1))
}

struct Found {
    game: Owned,
    paths: Vec<(usize, String)>,
    menu: Option<Menu>,
}

/// Reads from the open game the path of the chart being played, or of the last one, and the choice
/// in the song list. Nothing in the game is changed.
pub struct Chart {
    pid: u32,
    found: Option<Found>,
    /// The module is only loaded some time after the game opens.
    next: Instant,
    tries: u32,
}

impl Chart {
    pub fn new(pid: u32) -> Self {
        Self { pid, found: None, next: Instant::now(), tries: 0 }
    }

    fn find(&self) -> Option<Found> {
        let (base, dll) = module(self.pid)?;
        let dll = open_dll(&dll)?;
        let menu = Menu::new(base, &dll);
        let places = locate(&dll).unwrap_or_default();
        let h = unsafe { OpenProcess(PROCESS_VM_READ, 0, self.pid) };
        (!h.is_null()).then(|| Found { game: Owned(h), paths: places.into_iter().map(|o| (base + o, String::new())).collect(), menu })
    }

    fn ready(&mut self) -> Option<&mut Found> {
        if self.found.is_none() && self.tries < 30 && Instant::now() >= self.next {
            self.found = self.find();
            self.tries += 1;
            self.next = Instant::now() + Duration::from_secs(5);
        }
        self.found.as_mut()
    }

    /// The last to change comes first.
    pub fn paths(&mut self) -> Vec<String> {
        let Some(Found { game, paths: places, .. }) = self.ready() else { return vec![] };
        for i in 0..places.len() {
            let now = read(game, places[i].0);
            if now != places[i].1 {
                places[i].1 = now;
                places[..=i].rotate_right(1);
            }
        }
        places.iter().filter(|p| !p.1.is_empty()).map(|p| p.1.clone()).collect()
    }

    /// Song and difficulty under the cursor in the song list.
    pub fn selected(&mut self) -> Option<(u32, u8)> {
        let Found { game, menu, .. } = self.ready()?;
        menu.as_mut()?.selected(game)
    }
}

fn bytes(game: &Owned, at: usize, len: usize) -> Option<Vec<u8>> {
    let mut b = vec![0; len];
    let mut n = 0;
    let ok = unsafe { ReadProcessMemory(game.0, at as _, b.as_mut_ptr().cast(), len, &mut n) };
    (ok != 0 && n == len).then_some(b)
}

fn word(game: &Owned, at: usize) -> Option<usize> {
    let mut b = [0u8; 8];
    let mut n = 0;
    let ok = unsafe { ReadProcessMemory(game.0, at as _, b.as_mut_ptr().cast(), 8, &mut n) };
    (ok != 0 && n == 8).then(|| usize::from_le_bytes(b))
}

/// Text at an address of the game, or nothing if it cannot be read.
fn read(game: &Owned, at: usize) -> String {
    let mut b = [0u8; 256];
    let mut n = 0;
    let ok = unsafe { ReadProcessMemory(game.0, at as _, b.as_mut_ptr().cast(), b.len(), &mut n) };
    let end = b.iter().position(|c| *c == 0).filter(|_| ok != 0).unwrap_or(0);
    String::from_utf8_lossy(&b[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_chart_path_in_the_real_game() {
        let dll = Path::new("../modules/soundvoltex.dll");
        if dll.is_file() {
            let dll = open_dll(dll).unwrap();
            println!("{:#x?}", locate(&dll).expect("not found"));
            println!("{:#x?}", kinds(&dll).expect("not found"));
        }
    }

    #[test]
    fn other_files_are_harmless() {
        assert_eq!(locate(b""), None);
        assert_eq!(locate(&[0x40; 4096]), None);
        assert!(kinds(b"").is_none() && kinds(&[0x40; 4096]).is_none());
        assert!(Chart::new(0).paths().is_empty() && Chart::new(0).selected().is_none());
    }
}
