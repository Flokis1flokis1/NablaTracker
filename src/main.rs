#![windows_subsystem = "windows"]

mod app;
#[cfg(windows)]
mod capture;
mod charts;
mod coach;
mod crew;
mod custom;
#[cfg(windows)]
mod film;
mod game;
mod i18n;
mod ifs;
mod images;
mod more;
mod options;
mod pages;
mod period;
mod procs;
#[cfg(windows)]
mod record;
mod presence;
mod scene;
#[cfg(windows)]
mod sound;
mod store;
mod theme;
mod watcher;

use eframe::egui;
use std::path::PathBuf;

/// History folder: next to the executable, unless NABLA_DATA says otherwise. On Linux programs are
/// usually installed where they cannot write, so there it is in the user's data folder, unless a
/// `userdata` folder already exists next to the executable.
fn data_dir(exe: &std::path::Path) -> PathBuf {
    if let Some(d) = std::env::var_os("NABLA_DATA") {
        return PathBuf::from(d);
    }
    let beside = exe.parent().unwrap_or(exe).join("userdata");
    if cfg!(windows) || beside.is_dir() {
        return beside;
    }
    let absolute = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    absolute("XDG_DATA_HOME")
        .or_else(|| Some(absolute("HOME")?.join(".local/share")))
        .map_or(beside, |d| d.join("nabla-tracker"))
}

fn main() -> eframe::Result {
    // Inside an AppImage the running file is in a temporary folder; this is where the user keeps it.
    let image = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| cfg!(not(windows)) && p.is_file());
    let exe = image.or_else(|| std::env::current_exe().ok()).unwrap_or_default();
    let mut store = store::Store::open(data_dir(&exe));
    if !game::is_game_dir(&store.cfg.game_dir) {
        let cwd = std::env::current_dir().unwrap_or_default();
        if let Some(d) = game::find_game_dir(&exe).or_else(|| game::find_game_dir(&cwd)) {
            store.cfg.game_dir = d;
        }
    }

    let mut size = [1040.0, 1280.0];
    if let Some(s) = std::env::var("NABLA_SIZE").ok().filter(|_| cfg!(feature = "shots")) {
        let v: Vec<f32> = s.split('x').filter_map(|n| n.parse().ok()).collect();
        if let [w, h] = v[..] {
            size = [w, h];
        }
    }
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).map(|i| i.to_rgba8()).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("NABLA TRACKER")
        .with_app_id("nabla-tracker")
        .with_inner_size(size)
        .with_min_inner_size([760.0, 600.0])
        .with_clamp_size_to_monitor_size(true);
    if let Some(i) = icon {
        viewport =
            viewport.with_icon(egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() });
    }
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let done = eframe::run_native("nabla-tracker", options, Box::new(move |cc| Ok(Box::new(app::App::new(&cc.egui_ctx, store)))));
    #[cfg(windows)]
    record::shutdown();
    done
}
