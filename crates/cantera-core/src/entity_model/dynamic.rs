use image::RgbaImage;
use rustc_hash::FxHashMap;
use std::sync::{Arc, RwLock};
#[derive(Debug, Default)]
pub struct DynamicTextures {
    images: RwLock<FxHashMap<Arc<str>, Arc<RgbaImage>>>,
}
impl DynamicTextures {
    pub fn get(&self, name: &str) -> Option<Arc<RgbaImage>> {
        self.images
            .read()
            .expect("dynamic texture lock poisoned")
            .get(name)
            .cloned()
    }
    pub fn insert(&self, key_hash: u64, img: RgbaImage) -> Arc<str> {
        let name: Arc<str> = format!("cantera:dyn/{key_hash:x}").into();
        self.images
            .write()
            .expect("dynamic texture lock poisoned")
            .entry(name.clone())
            .or_insert_with(|| Arc::new(img));
        name
    }
}
