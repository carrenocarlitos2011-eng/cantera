//! Lazy CPU thumbnails for the block picker.
use eframe::egui::{self, ColorImage, TextureHandle};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};

pub struct Thumbs {
    tx: Sender<String>,
    rx: Receiver<(String, ColorImage)>,
    cache: HashMap<String, TextureHandle>,
    pending: HashSet<String>,
    order: VecDeque<String>,
    budget: usize,
}
impl Default for Thumbs {
    fn default() -> Self {
        let (tx, jobs) = mpsc::channel::<String>();
        let (results, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(id) = jobs.recv() {
                let image = render_thumbnail(&id);
                if results.send((id, image)).is_err() {
                    break;
                }
            }
        });
        Self {
            tx,
            rx,
            cache: HashMap::new(),
            pending: HashSet::new(),
            order: VecDeque::new(),
            budget: 8,
        }
    }
}
impl Thumbs {
    pub fn begin_frame(&mut self) {
        self.budget = 8;
    }
    fn request(&mut self, id: &str) -> bool {
        if self.budget == 0 || self.pending.contains(id) {
            return false;
        }
        self.budget -= 1;
        self.pending.insert(id.to_string());
        self.tx.send(id.to_string()).is_ok()
    }
    #[cfg(test)]
    pub fn request_for_test(&mut self, id: &str) -> bool {
        self.request(id)
    }
    pub fn get(&mut self, ctx: &egui::Context, id: &str) -> Option<TextureHandle> {
        while let Ok((key, image)) = self.rx.try_recv() {
            self.pending.remove(&key);
            let texture = ctx.load_texture(&key, image, egui::TextureOptions::NEAREST);
            self.cache.insert(key.clone(), texture);
            self.order.push_back(key);
            if self.order.len() > 4096 {
                if let Some(old) = self.order.pop_front() {
                    self.cache.remove(&old);
                }
            }
        }
        if let Some(texture) = self.cache.get(id).cloned() {
            self.order.retain(|x| x != id);
            self.order.push_back(id.to_string());
            return Some(texture);
        }
        if self.request(id) || self.pending.contains(id) {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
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
