use cantera_render::{Backend, Options, Renderer, Side, View};
use cantera_world::{BlockId, World};
use glam::IVec3;
use std::io::Write;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

fn client() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut zip =
        zip::ZipWriter::new(std::fs::File::create(dir.path().join("client.jar")).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("version.json", options).unwrap();
    zip.write_all(br#"{"id":"1.21.11","world_version":4671}"#)
        .unwrap();
    for (name, width, height, rgba) in [
        ("entity/signs/oak", 64, 32, [180, 130, 75, 255]),
        ("entity/chest/normal", 64, 64, [140, 90, 40, 255]),
        ("entity/banner_base", 64, 64, [240, 240, 240, 255]),
        ("entity/banner/base", 64, 64, [255, 255, 255, 255]),
    ] {
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&rgba.repeat((width * height) as usize))
                .unwrap();
        }
        zip.start_file(format!("assets/minecraft/textures/{name}.png"), options)
            .unwrap();
        zip.write_all(&png).unwrap();
    }
    zip.finish().unwrap();
    let catalog = cantera_core::catalog::BlockCatalog::from_client(
        &[dir.path().join("client.jar")],
        &[],
        &cantera_core::NoReport,
    )
    .unwrap();
    cantera_core::catalog::install(catalog);
    dir
}

fn sign_world(text: &str) -> World {
    let mut world = World::new();
    world.set(IVec3::ZERO, BlockId::parse("oak_sign[rotation=0]").unwrap());
    let nbt = cantera_world::sign(
        &[text],
        false,
        "black",
        false,
        cantera_core::version::latest().data_version,
    )
    .unwrap();
    world.set_entity(IVec3::ZERO, nbt);
    world
}

fn options() -> Options {
    Options {
        width: 256,
        height: 256,
        view: View::Side(Side::North),
        region: Some(cantera_world::IBox::new(
            IVec3::new(-1, 0, -1),
            IVec3::new(1, 2, 1),
        )),
        backend: Backend::Cpu,
        ssaa: 1,
        lod: false,
        ..Options::default()
    }
}

#[test]
fn sign_text_visible_in_raster() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = client();
    let mut blank = sign_world("");
    let mut text = sign_world("HELLO");
    let a = Renderer::new()
        .render(&mut blank, &options())
        .unwrap()
        .image;
    let b = Renderer::new().render(&mut text, &options()).unwrap().image;
    cantera_core::catalog::install(cantera_core::catalog::BlockCatalog::bundled());
    assert!(
        a.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.rgba.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count()
            > 20
    );
}

#[test]
fn render_scene_with_entities_matches_counts() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = client();
    let mut world = sign_world("HELLO");
    world.set(
        IVec3::new(3, 0, 0),
        BlockId::parse("chest[facing=north,type=single]").unwrap(),
    );
    world.set(
        IVec3::new(6, 0, 0),
        BlockId::parse("white_banner[rotation=0]").unwrap(),
    );
    let mut opts = options();
    opts.region = None;
    let render = Renderer::new().render(&mut world, &opts).unwrap();
    cantera_core::catalog::install(cantera_core::catalog::BlockCatalog::bundled());
    assert_eq!(render.quads, 49);
}

#[test]
fn no_jar_render_unchanged() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    cantera_core::catalog::install(cantera_core::catalog::BlockCatalog::bundled());
    let mut world = World::new();
    world.set(IVec3::ZERO, BlockId::parse("stone").unwrap());
    let first = Renderer::new().render(&mut world, &options()).unwrap();
    let second = Renderer::new().render(&mut world, &options()).unwrap();
    let hash = first
        .image
        .rgba
        .iter()
        .fold(14695981039346656037u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(1099511628211)
        });
    assert_eq!(hash, 9130979841290717645);
    assert_eq!(first.quads, 6);
    assert_eq!(first.image, second.image);
}

#[test]
fn gpu_matches_raster_with_textures() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = client();
    let mut world = sign_world("HELLO");
    let mut opts = options();
    let cpu = Renderer::new().render(&mut world, &opts).unwrap().image;
    opts.backend = Backend::Gpu;
    let gpu = Renderer::new().render(&mut world, &opts);
    cantera_core::catalog::install(cantera_core::catalog::BlockCatalog::bundled());
    let gpu = match gpu {
        Ok(render) => render.image,
        Err(cantera_render::RenderError::NoGpu(e))
            if e.starts_with("no graphics adapter found")
                || e.starts_with("could not open the adapter") =>
        {
            eprintln!("GPU unavailable: {e}");
            return;
        }
        Err(e) => panic!("GPU render failed: {e}"),
    };
    let mean = cpu
        .rgba
        .iter()
        .zip(&gpu.rgba)
        .map(|(&a, &b)| f64::from(a.abs_diff(b)))
        .sum::<f64>()
        / cpu.rgba.len() as f64;
    assert!(mean < 2.0, "mean channel difference: {mean}");
}
