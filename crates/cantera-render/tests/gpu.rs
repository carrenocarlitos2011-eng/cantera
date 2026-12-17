//! The GPU path must give the picture the software path gives. These tests
//! skip (and say so) on a machine with no adapter at all.

use cantera_render::*;
use cantera_world::{mix, BlockId, Cuboid, IBox, Pattern, World};
use glam::{IVec3, Vec3};

fn block(n: &str) -> BlockId {
    BlockId::parse(n).unwrap()
}

fn city() -> World {
    let mut w = World::new();
    let fill = |w: &mut World, a: IVec3, b: IVec3, p: Pattern| w.fill(&Cuboid(IBox::new(a, b)), &p);
    fill(
        &mut w,
        IVec3::new(0, -1, 0),
        IVec3::new(79, -1, 79),
        Pattern::Block(block("grass_block")),
    );
    for i in 0..6 {
        let x = 4 + i * 12;
        let tall = 6 + (i * 5) % 17;
        fill(
            &mut w,
            IVec3::new(x, 0, 10),
            IVec3::new(x + 7, tall, 20),
            mix(
                &[(block("stone_bricks"), 5), (block("mossy_stone_bricks"), 1)],
                i as u64,
            )
            .unwrap(),
        );
        fill(
            &mut w,
            IVec3::new(x + 2, 2, 20),
            IVec3::new(x + 5, 4, 20),
            Pattern::Block(block("glass")),
        );
    }
    w
}

fn opts(view: View, backend: Backend) -> Options {
    Options {
        width: 320,
        height: 240,
        view,
        backend,
        ssaa: 1,
        ..Options::default()
    }
}

#[test]
fn transparent_background_render_keeps_zero_alpha_outside_blocks() {
    let mut world = World::new();
    world.fill(
        &Cuboid(IBox::new(IVec3::ZERO, IVec3::splat(2))),
        &Pattern::Block(block("white_wool")),
    );
    let mut renderer = Renderer::new();
    for backend in [Backend::Cpu, Backend::Gpu] {
        let options = Options {
            width: 97,
            height: 73,
            ssaa: 2,
            background: [0; 4],
            ..opts(View::Iso { corner: 0 }, backend)
        };
        let image = match renderer.render(&mut world, &options) {
            Ok(rendered) => rendered.image,
            Err(RenderError::NoGpu(why)) => {
                eprintln!("SKIPPED GPU alpha check: {why}");
                continue;
            }
            Err(error) => panic!("{error}"),
        };
        for (x, y) in [(0, 0), (96, 0), (0, 72), (96, 72)] {
            assert_eq!(image.pixel(x, y), [0; 4], "{backend:?}");
        }
        assert_eq!(image.pixel(48, 36)[3], 255, "{backend:?}");
        // Supersampling must retain the color of the covered samples.
        let (pixels, _) = image.rgba.as_chunks::<4>();
        assert!(pixels.iter().any(|p| p[3] == 64));
        assert!(
            pixels
                .iter()
                .all(|p| p[3] == 0 || p[3] == 255 || p[0] >= 60),
            "{backend:?}"
        );
    }
}

/// Fraction of pixels that differ by more than `tol` in some channel.
fn differing(a: &Image, b: &Image, tol: i32) -> f64 {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let n = a.rgba.len() / 4;
    let bad = a
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.rgba.as_chunks::<4>().0)
        .filter(|(p, q)| (0..3).any(|k| (i32::from(p[k]) - i32::from(q[k])).abs() > tol))
        .count();
    bad as f64 / n as f64
}

fn gpu_or_skip(w: &mut World, view: View) -> Option<(Image, Image)> {
    let gpu = match render(w, &opts(view, Backend::Gpu)) {
        Ok(r) => r,
        Err(RenderError::NoGpu(why)) => {
            eprintln!("SKIPPED: no GPU adapter here ({why})");
            return None;
        }
        Err(e) => panic!("{e}"),
    };
    assert_eq!(gpu.backend, "gpu");
    let cpu = render(w, &opts(view, Backend::Cpu)).unwrap();
    Some((gpu.image, cpu.image))
}

#[test]
fn gpu_matches_cpu_on_every_fixed_view() {
    let mut w = city();
    for view in [
        View::Top,
        View::Iso { corner: 0 },
        View::Iso { corner: 2 },
        View::Side(Side::South),
        View::Side(Side::East),
    ] {
        let Some((gpu, cpu)) = gpu_or_skip(&mut w, view) else {
            return;
        };
        let d = differing(&gpu, &cpu, 12);
        // Edge pixels may land on either side of a triangle edge.
        assert!(d < 0.02, "{view:?}: {:.2}% of pixels differ", d * 100.0);
    }
}

#[test]
fn gpu_matches_cpu_with_a_perspective_camera_and_glass() {
    let mut w = city();
    let view = View::Free {
        eye: Vec3::new(40.0, 30.0, 70.0),
        target: Vec3::new(40.0, 5.0, 15.0),
        fov_deg: 60.0,
    };
    let Some((gpu, cpu)) = gpu_or_skip(&mut w, view) else {
        return;
    };
    let d = differing(&gpu, &cpu, 14);
    assert!(d < 0.03, "{:.2}% of pixels differ", d * 100.0);
}

#[test]
fn a_renderer_reuses_its_gpu_buffers_between_views() {
    let mut w = city();
    let mut r = Renderer::new();
    let first = match r.render(&mut w, &opts(View::Iso { corner: 0 }, Backend::Gpu)) {
        Ok(f) => f,
        Err(RenderError::NoGpu(why)) => {
            eprintln!("SKIPPED: no GPU adapter here ({why})");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    assert!(r.adapter().is_some());
    let second = r
        .render(&mut w, &opts(View::Iso { corner: 1 }, Backend::Gpu))
        .unwrap();
    assert_eq!(second.meshed_sections, 0, "no re-meshing for a new angle");
    assert_ne!(first.image, second.image);
    // And the same view twice is the same picture.
    let again = r
        .render(&mut w, &opts(View::Iso { corner: 0 }, Backend::Gpu))
        .unwrap();
    assert_eq!(first.image, again.image);
}

#[test]
fn auto_always_produces_a_picture() {
    let mut w = city();
    let r = render(&mut w, &opts(View::Top, Backend::Auto)).unwrap();
    assert!(r.backend == "gpu" || r.backend == "cpu");
    eprintln!("auto used {}", r.backend);
    assert_eq!((r.image.width, r.image.height), (320, 240));
}

#[test]
fn supersampled_gpu_picture_has_the_requested_size() {
    let mut w = city();
    let o = Options {
        ssaa: 2,
        ..opts(View::Iso { corner: 3 }, Backend::Gpu)
    };
    match render(&mut w, &o) {
        Ok(r) => assert_eq!((r.image.width, r.image.height), (320, 240)),
        Err(RenderError::NoGpu(_)) => eprintln!("SKIPPED: no GPU"),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn gpu_draws_inverted_stairs_and_fence_arms_like_cpu() {
    let row = |facing: &str| {
        let mut w = World::new();
        for x in 0..5 {
            w.set(
                IVec3::new(x, 0, 2),
                block(&format!("oak_stairs[facing={facing}]")),
            );
        }
        w
    };
    let view = View::Iso { corner: 0 };
    let (mut a, mut b) = (row("north"), row("south"));
    let Some((ga, ca)) = gpu_or_skip(&mut a, view) else {
        return;
    };
    let (gb, cb) = gpu_or_skip(&mut b, view).unwrap();
    assert!(
        differing(&ga, &gb, 12) > 0.005,
        "gpu cannot tell the stairs apart"
    );
    assert!(differing(&ca, &cb, 12) > 0.005);

    let mut fence = World::new();
    fence.set(IVec3::ZERO, block("oak_fence"));
    fence.set(IVec3::new(1, 0, 0), block("oak_fence"));
    let mut joined = fence.clone();
    joined.connect(None);
    let (gp, _) = gpu_or_skip(&mut fence, View::Top).unwrap();
    let (gj, cj) = gpu_or_skip(&mut joined, View::Top).unwrap();
    assert!(differing(&gp, &gj, 12) > 0.005, "gpu draws no fence arms");
    assert!(differing(&gj, &cj, 12) < 0.03);
}

#[test]
fn gpu_matches_cpu_with_leaves_ice_and_water() {
    let mut w = city();
    for (i, name) in ["oak_leaves", "ice", "tinted_glass", "water", "honey_block"]
        .iter()
        .enumerate()
    {
        let x = 4 + i as i32 * 12;
        w.fill(
            &Cuboid(IBox::new(IVec3::new(x, 0, 24), IVec3::new(x + 4, 3, 28))),
            &Pattern::Block(block(name)),
        );
    }
    let Some((gpu, cpu)) = gpu_or_skip(&mut w, View::Iso { corner: 0 }) else {
        return;
    };
    let d = differing(&gpu, &cpu, 14);
    assert!(d < 0.03, "{:.2}% of pixels differ", d * 100.0);
}
