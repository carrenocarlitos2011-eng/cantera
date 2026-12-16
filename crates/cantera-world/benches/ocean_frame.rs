//! Headless ocean frame benchmark: full mesh build plus warm offscreen frames.
//! Run with `cargo bench -p cantera-world --bench ocean_frame --offline -j 2`.

use cantera_render::{Backend, Options, Renderer, View};
use cantera_world::{BlockId, Cuboid, IBox, IVec3, World};
use glam::Vec3;
use std::time::{Duration, Instant};

const HEIGHT: u32 = 32;
const WARM_FRAMES: usize = 5;

fn side() -> u32 {
    std::env::var("CANTERA_OCEAN_BENCH_SIDE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(256)
}

fn world(block: &str, side: u32) -> World {
    let mut world = World::new();
    world.fill(
        &Cuboid(IBox::new(
            IVec3::ZERO,
            IVec3::new(side as i32 - 1, HEIGHT as i32 - 1, side as i32 - 1),
        )),
        &cantera_world::Pattern::Block(BlockId::parse(block).unwrap()),
    );
    world
}

fn options(backend: Backend, side: u32) -> Options {
    Options {
        width: 640,
        height: 360,
        view: View::Free {
            eye: Vec3::new(side as f32 / 2.0, 10.0, -80.0),
            target: Vec3::new(side as f32 / 2.0, 0.0, side as f32 / 2.0),
            fov_deg: 60.0,
        },
        backend,
        ssaa: 1,
        lod: false,
        ..Options::default()
    }
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn measure(name: &str, block: &str, backend: Backend) -> (Duration, Duration, &'static str, usize) {
    let side = side();
    let mut world = world(block, side);
    let mut renderer = Renderer::new();
    let opts = options(backend, side);
    let start = Instant::now();
    let first = renderer.render(&mut world, &opts).unwrap();
    let build_and_frame = start.elapsed();
    let used_backend = first.backend;
    let quads = first.quads;
    let mut frames = Vec::with_capacity(WARM_FRAMES);
    for _ in 0..WARM_FRAMES {
        let start = Instant::now();
        let rendered = renderer.render(&mut world, &opts).unwrap();
        std::hint::black_box(rendered.image);
        frames.push(start.elapsed());
    }
    let warm = median(frames.clone());
    println!(
        "{name}: size={side}x{HEIGHT}x{side}, resolution=640x360, backend={used_backend}, quads={quads}, first_mesh_plus_frame={build_and_frame:.3?}, warm_frames={frames:?}, warm_median={warm:.3?}"
    );
    (build_and_frame, warm, used_backend, quads)
}

fn main() {
    if let Some(block) = std::env::var_os("CANTERA_OCEAN_BENCH_BLOCK") {
        let jar = std::env::var_os("CANTERA_TEST_JAR").expect("CANTERA_TEST_JAR is required");
        let catalog = cantera_core::catalog::BlockCatalog::from_client(
            &[jar.into()],
            &[],
            &cantera_core::NoReport,
        )
        .expect("load benchmark client jar");
        cantera_core::catalog::install(catalog);
        let block = block.to_string_lossy();
        measure(&format!("textured_{block}"), &block, Backend::Auto);
        return;
    }
    // Auto prefers cantera-render's offscreen GPU, with its deterministic CPU raster fallback.
    let (ocean_total, ocean_frame, ocean_backend, _) = measure("ocean", "water", Backend::Auto);
    let (stone_total, stone_frame, stone_backend, _) = measure("stone", "stone", Backend::Auto);
    println!(
        "ocean_frame comparison: warm ratio={:.3}x; first-render ratio={:.3}x",
        ocean_frame.as_secs_f64() / stone_frame.as_secs_f64(),
        ocean_total.as_secs_f64() / stone_total.as_secs_f64()
    );
    assert_eq!(
        ocean_backend, stone_backend,
        "comparison must use same backend"
    );
    if let Some(jar) = std::env::var_os("CANTERA_TEST_JAR") {
        let catalog = cantera_core::catalog::BlockCatalog::from_client(
            &[jar.into()],
            &[],
            &cantera_core::NoReport,
        )
        .expect("load benchmark client jar");
        cantera_core::catalog::install(catalog);
        let (ocean_total, ocean_frame, ocean_backend, _) =
            measure("textured_ocean", "water", Backend::Auto);
        let (stone_total, stone_frame, stone_backend, _) =
            measure("textured_stone", "stone", Backend::Auto);
        assert_eq!(ocean_backend, stone_backend);
        println!(
            "textured comparison: warm ratio={:.3}x; first-render ratio={:.3}x",
            ocean_frame.as_secs_f64() / stone_frame.as_secs_f64(),
            ocean_total.as_secs_f64() / stone_total.as_secs_f64()
        );
    }
}
