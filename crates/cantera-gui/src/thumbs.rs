//! Lazy CPU thumbnails for the block picker.
use eframe::egui::{self, ColorImage, TextureHandle};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Arc;

const MAX_PENDING: usize = 8;
const CACHE_CAPACITY: usize = 4096;

struct Request {
    id: String,
    generation: usize,
}

pub struct Thumbs {
    tx: SyncSender<Request>,
    rx: Receiver<(Request, ColorImage)>,
    generation: Arc<AtomicUsize>,
    cache: HashMap<String, (TextureHandle, u64)>,
    pending: HashSet<String>,
    last_upload_frame: Option<u64>,
}
impl Default for Thumbs {
    fn default() -> Self {
        let (tx, jobs) = mpsc::sync_channel::<Request>(MAX_PENDING);
        let (results, rx) = mpsc::sync_channel(MAX_PENDING);
        let generation = Arc::new(AtomicUsize::new(0));
        let current = Arc::clone(&generation);
        std::thread::spawn(move || {
            // Small renders still use Rayon internally. Keep them off the shared
            // pool so a burst of thumbnails doesn't wake every render worker.
            let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(1).build() else {
                return;
            };
            while let Ok(job) = jobs.recv() {
                if job.generation != current.load(Ordering::Relaxed) {
                    continue;
                }
                let image = pool.install(|| render_thumbnail(&job.id));
                if job.generation == current.load(Ordering::Relaxed)
                    && results.send((job, image)).is_err()
                {
                    break;
                }
            }
        });
        Self {
            tx,
            rx,
            generation,
            cache: HashMap::new(),
            pending: HashSet::new(),
            last_upload_frame: None,
        }
    }
}
impl Thumbs {
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        let frame = ctx.cumulative_frame_nr();
        if self.last_upload_frame == Some(frame) {
            return;
        }
        self.last_upload_frame = Some(frame);
        let generation = self.generation.load(Ordering::Relaxed);
        let Ok((job, image)) = self.rx.try_recv() else {
            return;
        };
        if job.generation != generation {
            return;
        }
        self.pending.remove(&job.id);
        let texture = ctx.load_texture(&job.id, image, egui::TextureOptions::NEAREST);
        self.cache.insert(job.id, (texture, frame));
        if self.cache.len() > CACHE_CAPACITY {
            let oldest = self
                .cache
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .unwrap()
                .0
                .clone();
            self.cache.remove(&oldest);
        }
    }

    pub fn generation(&self) -> usize {
        self.generation.load(Ordering::Relaxed)
    }

    pub fn cancel_pending(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.pending.clear();
    }

    fn request(&mut self, id: &str) -> bool {
        if self.pending.len() >= MAX_PENDING || self.pending.contains(id) {
            return false;
        }
        let job = Request {
            id: id.to_owned(),
            generation: self.generation.load(Ordering::Relaxed),
        };
        if self.tx.try_send(job).is_err() {
            return false;
        }
        self.pending.insert(id.to_string());
        true
    }
    #[cfg(test)]
    pub fn request_for_test(&mut self, id: &str) -> bool {
        self.request(id)
    }
    pub fn get(&mut self, ctx: &egui::Context, id: &str) -> Option<TextureHandle> {
        if let Some((texture, used)) = self.cache.get_mut(id) {
            *used = ctx.cumulative_frame_nr();
            return Some(texture.clone());
        }
        self.request(id);
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        None
    }
}
pub fn render_thumbnail(id: &str) -> ColorImage {
    let mut world = cantera_world::World::new();
    let block = cantera_world::BlockId::parse(id)
        .or_else(|_| cantera_world::BlockId::parse("minecraft:stone"))
        .expect("stone exists");
    world.set(glam::IVec3::ZERO, block);
    let options = cantera_render::Options {
        width: 64,
        height: 64,
        backend: cantera_render::Backend::Cpu,
        background: [0, 0, 0, 0],
        ssaa: 1,
        lod: false,
        ..Default::default()
    };
    match cantera_render::render(&mut world, &options) {
        Ok(result)
            if result
                .image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] != 0) =>
        {
            ColorImage::from_rgba_unmultiplied([64, 64], &result.image.rgba)
        }
        _ => fallback(),
    }
}

fn fallback() -> ColorImage {
    let mut image = ColorImage::filled([64, 64], egui::Color32::TRANSPARENT);
    for y in 10..54 {
        for x in 8..56 {
            let dx = (x as i32 - 32).abs();
            let color = if y < 30 && dx * 2 + (y as i32 - 20).abs() * 4 < 52 {
                Some(egui::Color32::from_gray(170))
            } else if (24..50).contains(&y) && dx < 23 && (y as i32 - 38) + dx / 2 < 22 {
                Some(if x < 32 {
                    egui::Color32::from_gray(105)
                } else {
                    egui::Color32::from_gray(135)
                })
            } else {
                None
            };
            if let Some(c) = color {
                image[(x, y)] = c;
            }
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uploads_are_bounded_per_frame_and_cancelled_results_are_skipped() {
        let (tx, _jobs) = mpsc::sync_channel(MAX_PENDING);
        let (results, rx) = mpsc::sync_channel(MAX_PENDING);
        let mut thumbs = Thumbs {
            tx,
            rx,
            generation: Arc::new(AtomicUsize::new(0)),
            cache: HashMap::new(),
            pending: HashSet::new(),
            last_upload_frame: None,
        };
        thumbs.cancel_pending();
        for (id, generation) in [("old-a", 0), ("old-b", 0), ("a", 1), ("b", 1), ("c", 1)] {
            let job = Request {
                id: id.into(),
                generation,
            };
            let image = ColorImage::filled([1, 1], egui::Color32::WHITE);
            results.send((job, image)).unwrap();
        }
        let ctx = egui::Context::default();
        for expected in [0, 0, 1, 2, 3] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                thumbs.begin_frame(ui.ctx());
                thumbs.begin_frame(ui.ctx());
                assert_eq!(thumbs.cache.len(), expected);
                assert!(!thumbs.cache.contains_key("old-a"));
                assert!(!thumbs.cache.contains_key("old-b"));
            });
            output.textures_delta.clear();
        }
    }
}
