//! Loads images from disk in the background, with a memory limit.

use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

const BUDGET: usize = 96 * 1024 * 1024;

type Key = (PathBuf, u32);

enum Slot {
    Loading,
    Missing,
    Ready(TextureHandle),
}

pub struct Images {
    slots: HashMap<Key, (Slot, u64)>,
    queue: Arc<(Mutex<Vec<Key>>, Condvar)>,
    rx: Receiver<(Key, Option<ColorImage>)>,
    ctx: Context,
    frame: u64,
}

fn decode(path: &Path, max: u32) -> Option<ColorImage> {
    let img = image::open(path).ok()?;
    let img = if img.width().max(img.height()) > max { img.thumbnail(max, max) } else { img };
    let img = img.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

impl Images {
    pub fn new(ctx: &Context) -> Self {
        let queue: Arc<(Mutex<Vec<Key>>, Condvar)> = Arc::default();
        let (tx, rx) = channel();
        for _ in 0..2 {
            let (queue, tx, ctx): (_, Sender<_>, _) = (queue.clone(), tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                loop {
                    let key = {
                        let mut q = queue.0.lock().unwrap();
                        loop {
                            // The most recent request is what is on screen now.
                            if let Some(k) = q.pop() {
                                break k;
                            }
                            q = queue.1.wait(q).unwrap();
                        }
                    };
                    let img = decode(&key.0, key.1);
                    if tx.send((key, img)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self { slots: HashMap::new(), queue, rx, ctx: ctx.clone(), frame: 0 }
    }

    /// Call once per frame, before drawing.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        for (key, img) in self.rx.try_iter().collect::<Vec<_>>() {
            let slot = match img {
                Some(i) => Slot::Ready(self.ctx.load_texture(
                    key.0.to_string_lossy(),
                    i,
                    TextureOptions::LINEAR.with_mipmap_mode(Some(eframe::egui::TextureFilter::Linear)),
                )),
                None => Slot::Missing,
            };
            self.slots.insert(key, (slot, self.frame));
        }
        let size = |s: &Slot| if let Slot::Ready(t) = s { t.byte_size() } else { 0 };
        let mut total: usize = self.slots.values().map(|s| size(&s.0)).sum();
        if total > BUDGET {
            let mut old: Vec<(u64, Key)> = self
                .slots
                .iter()
                .filter(|(_, s)| matches!(s.0, Slot::Ready(_)) && s.1 + 2 < self.frame)
                .map(|(k, s)| (s.1, k.clone()))
                .collect();
            old.sort_by_key(|o| o.0);
            for (_, k) in old {
                if total <= BUDGET * 3 / 4 {
                    break;
                }
                if let Some(s) = self.slots.remove(&k) {
                    total -= size(&s.0);
                }
            }
        }
    }

    /// Ready texture, or `None` while loading (or if the file does not exist).
    pub fn get(&mut self, path: &Path, max: u32) -> Option<TextureHandle> {
        let key = (path.to_path_buf(), max);
        if let Some((slot, used)) = self.slots.get_mut(&key) {
            *used = self.frame;
            return if let Slot::Ready(t) = slot { Some(t.clone()) } else { None };
        }
        self.slots.insert(key.clone(), (Slot::Loading, self.frame));
        self.queue.0.lock().unwrap().push(key);
        self.queue.1.notify_one();
        None
    }

    #[cfg(feature = "shots")]
    pub fn idle(&self) -> bool {
        !self.slots.values().any(|s| matches!(s.0, Slot::Loading))
    }
}
