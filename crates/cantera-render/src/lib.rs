//! Renders cantera worlds to pictures without a window: greedy-meshed
//! sections (re-meshed only where they changed), an orthographic or
//! perspective camera, and either the GPU or a software fallback.

mod gpu;
mod look;
pub mod mesh;
mod overlay;
mod raster;
mod scene;
mod slice;
mod view;

pub use look::{look, Look};
pub use mesh::{mesh_section, FreeQuad, Mesh, Quad, MAX_LOD, SHADE};
pub use overlay::IssueMarker;
pub use raster::Image;
pub use scene::{touches, Scene, Update};
pub use slice::{layer_material_counts, slice_image, slice_with_options};
pub use view::{camera, Camera, Side, View};

use cantera_world::{IBox, World};
use glam::{IVec3, Vec3};

#[derive(Debug)]
pub enum RenderError {
    /// The world (or the chosen region) has nothing to draw.
    Empty,
    /// The size is zero or too big.
    BadSize(String),
    /// A GPU was demanded and could not be used.
    NoGpu(String),
    Png(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::Empty => write!(f, "nothing to render: the world has no blocks there"),
            RenderError::BadSize(s) => write!(f, "{s}"),
            RenderError::NoGpu(s) => write!(f, "no usable GPU: {s}"),
            RenderError::Png(s) => write!(f, "could not encode the PNG: {s}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Which engine draws the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    /// The GPU when there is one (hardware or the driver's software
    /// adapter), else the CPU rasterizer.
    #[default]
    Auto,
    Gpu,
    Cpu,
}

/// Directional and hemisphere lighting for a still image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    pub sun_dir: [f32; 3],
    pub sun_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub ambient: f32,
    pub clay_mix: f32,
}

impl Lighting {
    fn faces(self) -> [[f32; 3]; 6] {
        let sun = Vec3::from_array(self.sun_dir).normalize_or_zero();
        let sky = Vec3::from_array(self.sky_color);
        let ground = Vec3::from_array(self.ground_color);
        let direct = Vec3::from_array(self.sun_color);
        [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
        ]
        .map(|n| {
            (ground.lerp(sky, n.y * 0.5 + 0.5) * self.ambient + direct * n.dot(sun).max(0.0))
                .to_array()
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub width: u32,
    pub height: u32,
    pub view: View,
    /// Frame (and keep only) this part of the world.
    pub region: Option<IBox>,
    pub background: [u8; 4],
    pub lighting: Option<Lighting>,
    /// Override the camera aspect for a rounded, lower-resolution preview.
    pub framing_aspect: Option<f32>,
    /// Draw coordinate lines and numbers.
    pub grid: bool,
    /// Draw the x/y/z axes from the minimum corner.
    pub axes: bool,
    pub backend: Backend,
    /// Anti-aliasing: samples per pixel side (1, 2 or 4).
    pub ssaa: u32,
    /// Pick coarser meshes for far or small things.
    pub lod: bool,
    /// Blocks to circle on the finished picture (see [`IssueMarker`]).
    pub markers: Vec<IssueMarker>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            width: 1024,
            height: 768,
            view: View::default(),
            region: None,
            background: [24, 28, 38, 255],
            lighting: None,
            framing_aspect: None,
            grid: false,
            axes: false,
            backend: Backend::Auto,
            ssaa: 2,
            lod: true,
            markers: Vec::new(),
        }
    }
}

/// A finished picture and how it was made.
pub struct Rendered {
    pub image: Image,
    /// `"gpu"` or `"cpu"`.
    pub backend: &'static str,
    pub quads: usize,
    pub meshed_sections: usize,
}

pub const MAX_SIDE: u32 = 16384;

pub(crate) fn check_size(w: u32, h: u32) -> Result<(), RenderError> {
    if w == 0 || h == 0 {
        return Err(RenderError::BadSize(format!(
            "the picture must be at least 1x1, got {w}x{h}"
        )));
    }
    if w > MAX_SIDE || h > MAX_SIDE || u64::from(w) * u64::from(h) > 100_000_000 {
        return Err(RenderError::BadSize(format!(
            "{w}x{h} is too big; the limit is {MAX_SIDE} per side and 100 megapixels"
        )));
    }
    Ok(())
}

/// Keeps meshes (and GPU buffers) between renders, so drawing a world again
/// after a small edit only re-meshes what changed.
#[derive(Default)]
pub struct Renderer {
    scene: Scene,
    gpu: gpu::GpuState,
    geometry_key: Option<(u64, Option<IBox>)>,
    geometry: Vec<FreeQuad>,
    textures: Vec<Option<mesh::TextureQuad>>,
}

impl Renderer {
    pub fn new() -> Self {
        Renderer::default()
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// The graphics adapter in use, once a GPU render has opened one.
    pub fn adapter(&self) -> Option<&str> {
        self.gpu.adapter()
    }

    pub fn render(&mut self, world: &mut World, opts: &Options) -> Result<Rendered, RenderError> {
        check_size(opts.width, opts.height)?;
        let bounds = match (opts.region, world.bounds()) {
            (Some(r), _) => r,
            (None, Some(b)) => b,
            (None, None) => return Err(RenderError::Empty),
        };
        let cam = view::camera_with_aspect(
            &opts.view,
            &bounds,
            opts.width,
            opts.height,
            opts.framing_aspect,
        );
        let lod_of = |key: IVec3| -> u8 {
            if !opts.lod {
                return 0;
            }
            let centre = (key * 16 + IVec3::splat(8)).as_vec3();
            let ppb = if cam.ortho {
                cam.pixels_per_block
            } else {
                cam.focal_px / (centre - cam.eye).length().max(1.0)
            };
            let ppb = ppb * opts.ssaa.max(1) as f32;
            if ppb >= 1.5 {
                0
            } else {
                ((1.5 / ppb.max(1e-4)).log2().floor() as i64).clamp(0, i64::from(MAX_LOD)) as u8
            }
        };
        let profile = std::env::var_os("CANTERA_PROFILE_RENDER").is_some();
        let started = std::time::Instant::now();
        let update = self.scene.update(world, &lod_of);
        let meshing = started.elapsed();
        let started = std::time::Instant::now();
        let key = (self.scene.version(), opts.region);
        if self.geometry_key != Some(key) {
            let mut texture_by_address = rustc_hash::FxHashMap::default();
            for (_, mesh) in self.scene.meshes() {
                for (free, clear, index, texture) in &mesh.textures {
                    let address = if *free {
                        let quad = if *clear {
                            &mesh.free_clear[*index]
                        } else {
                            &mesh.free_opaque[*index]
                        };
                        quad as *const FreeQuad as usize
                    } else {
                        let quad = if *clear {
                            &mesh.clear[*index]
                        } else {
                            &mesh.opaque[*index]
                        };
                        quad as *const Quad as usize
                    };
                    texture_by_address.insert(address, texture);
                }
            }
            let textures: Vec<_> = self
                .scene
                .quads(opts.region)
                .map(|q| {
                    texture_by_address
                        .get(&(q as *const Quad as usize))
                        .cloned()
                        .cloned()
                })
                .chain(self.scene.free_quads(opts.region).map(|q| {
                    texture_by_address
                        .get(&(q as *const FreeQuad as usize))
                        .cloned()
                        .cloned()
                }))
                .collect();
            let geometry: Vec<FreeQuad> = self
                .scene
                .quads(opts.region)
                .map(FreeQuad::from)
                .chain(self.scene.free_quads(opts.region).copied())
                .collect();
            self.geometry = geometry;
            self.textures = textures;
            self.geometry_key = Some(key);
        }
        let quads: Vec<&FreeQuad> = self.geometry.iter().collect();
        let textures: Vec<_> = self.textures.iter().map(Option::as_ref).collect();
        if quads.is_empty() {
            return Err(RenderError::Empty);
        }
        let geometry_time = started.elapsed();
        let started = std::time::Instant::now();
        let (mut image, used) = match opts.backend {
            Backend::Cpu => (raster::render_cpu(&quads, &textures, &cam, opts), "cpu"),
            Backend::Gpu | Backend::Auto => {
                match self.gpu.render(&self.scene, &quads, &textures, &cam, opts) {
                    Ok(img) => (img, "gpu"),
                    Err(e) if opts.backend == Backend::Gpu => return Err(RenderError::NoGpu(e)),
                    Err(_) => (raster::render_cpu(&quads, &textures, &cam, opts), "cpu"),
                }
            }
        };
        if profile {
            eprintln!(
                "render profile: mesh={meshing:?}, geometry={geometry_time:?}, gpu_or_cpu={:?}",
                started.elapsed()
            );
        }
        if opts.grid {
            let top = matches!(opts.view, View::Top);
            overlay::grid(&mut image, &cam, &bounds, bounds.min.y as f32, top);
        }
        if opts.axes {
            let len = (bounds.size().max_element() as f32 / 4.0).clamp(2.0, 64.0);
            overlay::axes(&mut image, &cam, bounds.min.as_vec3(), len);
        }
        if !opts.markers.is_empty() {
            overlay::markers(&mut image, &cam, &opts.markers);
        }
        Ok(Rendered {
            image,
            backend: used,
            quads: quads.len(),
            meshed_sections: update.meshed,
        })
    }
}

/// Renders `world` once, without keeping anything.
pub fn render(world: &mut World, opts: &Options) -> Result<Rendered, RenderError> {
    Renderer::new().render(world, opts)
}

/// Writes `image` as a PNG file, replacing any earlier file only when done.
pub fn save_png(image: &Image, path: &std::path::Path) -> Result<(), RenderError> {
    let bytes = image
        .to_png()
        .map_err(|e| RenderError::Png(e.to_string()))?;
    let tmp = path.with_extension("png.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| RenderError::Png(format!("{}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        RenderError::Png(format!("{}: {e}", path.display()))
    })
}
