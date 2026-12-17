//! End-to-end checks of the software path: pictures of small worlds whose
//! pixels can be predicted.

use cantera_render::*;
use cantera_world::{mix, BlockId, Cuboid, IBox, Pattern, World};
use glam::{IVec3, Vec3};

fn block(n: &str) -> BlockId {
    BlockId::parse(n).unwrap()
}

fn world_of(boxes: &[(IVec3, IVec3, &str)]) -> World {
    let mut w = World::new();
    for (a, b, n) in boxes {
        w.fill(&Cuboid(IBox::new(*a, *b)), &Pattern::Block(block(n)));
    }
    w
}

fn cpu(view: View) -> Options {
    Options {
        width: 200,
        height: 200,
        view,
        backend: Backend::Cpu,
        ssaa: 1,
        background: [10, 20, 30, 255],
        ..Options::default()
    }
}

fn shaded(name: &str, face: usize) -> [u8; 3] {
    let l = look(block(name));
    let s = SHADE[face];
    l.rgb.map(|c| (f32::from(c) * s).round() as u8)
}

fn close(a: [u8; 4], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (i32::from(a[i]) - i32::from(b[i])).abs() <= tol)
}

#[test]
fn transparent_background_keeps_rendered_pixels() {
    let mut options = cpu(View::Top);
    options.background = [0; 4];
    for (block, alpha) in [("stone", 255..=255), ("glass", 1..=254)] {
        let mut world = world_of(&[(IVec3::ZERO, IVec3::ZERO, block)]);
        let image = cantera_render::render(&mut world, &options).unwrap().image;
        assert_eq!(image.pixel(0, 0), [0; 4]);
        assert!(alpha.contains(&image.pixel(image.width / 2, image.height / 2)[3]));
    }
}

#[test]
fn top_view_of_a_cube_is_its_top_color_with_background_around() {
    let mut w = world_of(&[(IVec3::ZERO, IVec3::splat(9), "stone")]);
    let r = render(&mut w, &cpu(View::Top)).unwrap();
    assert_eq!(r.backend, "cpu");
    assert_eq!((r.image.width, r.image.height), (200, 200));
    assert!(close(r.image.pixel(100, 100), shaded("stone", 2), 1));
    // The box fills the picture (square box, square picture), so shrink it
    // with a wide picture and look at the margin.
    let wide = Options {
        width: 400,
        ..cpu(View::Top)
    };
    let r = render(&mut w, &wide).unwrap();
    assert_eq!(r.image.pixel(2, 100), [10, 20, 30, 255]);
    assert!(close(r.image.pixel(200, 100), shaded("stone", 2), 1));
}

#[test]
fn iso_view_shows_three_faces_with_three_shades() {
    let mut w = world_of(&[(IVec3::ZERO, IVec3::splat(9), "stone")]);
    let r = render(&mut w, &cpu(View::Iso { corner: 0 })).unwrap();
    let mut colors = std::collections::HashSet::new();
    for y in 0..200 {
        for x in 0..200 {
            let p = r.image.pixel(x, y);
            if p != [10, 20, 30, 255] {
                colors.insert(p);
            }
        }
    }
    assert_eq!(colors.len(), 3, "{colors:?}");
    assert!(colors.contains(&[
        shaded("stone", 2)[0],
        shaded("stone", 2)[1],
        shaded("stone", 2)[2],
        255
    ]));
}

#[test]
fn nearer_things_hide_farther_ones() {
    // A red wall in front of a blue one, seen from the south.
    let mut w = world_of(&[
        (IVec3::new(0, 0, 0), IVec3::new(9, 9, 0), "blue_concrete"),
        (IVec3::new(0, 0, 5), IVec3::new(9, 9, 5), "red_concrete"),
    ]);
    let r = render(&mut w, &cpu(View::Side(Side::South))).unwrap();
    assert!(close(r.image.pixel(100, 100), shaded("red_concrete", 4), 1));
    let r = render(&mut w, &cpu(View::Side(Side::North))).unwrap();
    assert!(close(
        r.image.pixel(100, 100),
        shaded("blue_concrete", 5),
        1
    ));
}

#[test]
fn glass_tints_what_is_behind_it() {
    let mut w = world_of(&[
        (IVec3::new(0, 0, 0), IVec3::new(9, 9, 0), "red_concrete"),
        (IVec3::new(0, 0, 3), IVec3::new(9, 9, 3), "glass"),
    ]);
    let seen = render(&mut w, &cpu(View::Side(Side::South))).unwrap();
    let plain = {
        let mut p = world_of(&[(IVec3::new(0, 0, 0), IVec3::new(9, 9, 0), "red_concrete")]);
        render(&mut p, &cpu(View::Side(Side::South))).unwrap()
    };
    let (a, b) = (seen.image.pixel(100, 100), plain.image.pixel(100, 100));
    assert_ne!(a, b);
    // Still mostly red, but pulled toward the glass color.
    assert!(a[0] > a[1] && a[0] > a[2]);
    assert!(a[1] > b[1] || a[2] > b[2]);
}

#[test]
fn region_zoom_frames_the_region_and_hides_the_rest() {
    let mut w = world_of(&[
        (IVec3::new(0, 0, 0), IVec3::new(9, 4, 9), "stone"),
        (IVec3::new(40, 0, 0), IVec3::new(49, 4, 9), "gold_block"),
    ]);
    let all = render(&mut w, &cpu(View::Top)).unwrap();
    let zoom = render(
        &mut w,
        &Options {
            region: Some(IBox::new(IVec3::new(0, 0, 0), IVec3::new(9, 4, 9))),
            ..cpu(View::Top)
        },
    )
    .unwrap();
    assert!(zoom.quads < all.quads);
    // The zoomed picture is all stone; the wide one is not.
    assert!(close(zoom.image.pixel(100, 100), shaded("stone", 2), 1));
    assert!(close(zoom.image.pixel(5, 5), shaded("stone", 2), 1));
    assert!(!close(all.image.pixel(190, 100), shaded("stone", 2), 20));
}

#[test]
fn a_perspective_camera_sees_the_target_in_the_middle() {
    let mut w = world_of(&[(IVec3::ZERO, IVec3::splat(9), "lapis_block")]);
    let r = render(
        &mut w,
        &cpu(View::Free {
            eye: Vec3::new(30.0, 25.0, 30.0),
            target: Vec3::new(5.0, 5.0, 5.0),
            fov_deg: 45.0,
        }),
    )
    .unwrap();
    assert_ne!(r.image.pixel(100, 100), [10, 20, 30, 255]);
    assert_eq!(r.image.pixel(2, 2), [10, 20, 30, 255]);
    // An eye inside the cube must not crash and shows no far side artifacts.
    let inside = render(
        &mut w,
        &cpu(View::Free {
            eye: Vec3::new(5.0, 5.0, 5.0),
            target: Vec3::new(30.0, 5.0, 5.0),
            fov_deg: 60.0,
        }),
    );
    assert!(inside.is_ok());
}

#[test]
fn supersampling_smooths_edges_without_changing_size() {
    let mut w = world_of(&[(IVec3::ZERO, IVec3::splat(9), "stone")]);
    let one = render(&mut w, &cpu(View::Iso { corner: 1 })).unwrap();
    let four = render(
        &mut w,
        &Options {
            ssaa: 2,
            ..cpu(View::Iso { corner: 1 })
        },
    )
    .unwrap();
    assert_eq!(one.image.width, four.image.width);
    let distinct = |i: &Image| {
        let mut s = std::collections::HashSet::new();
        for y in 0..i.height {
            for x in 0..i.width {
                s.insert(i.pixel(x, y));
            }
        }
        s.len()
    };
    assert!(distinct(&four.image) > distinct(&one.image));
}

#[test]
fn errors_are_clear() {
    let mut empty = World::new();
    assert!(matches!(
        render(&mut empty, &cpu(View::Top)),
        Err(RenderError::Empty)
    ));
    let mut w = world_of(&[(IVec3::ZERO, IVec3::ONE, "stone")]);
    let bad = Options {
        width: 0,
        ..cpu(View::Top)
    };
    assert!(matches!(render(&mut w, &bad), Err(RenderError::BadSize(_))));
    let huge = Options {
        width: 50_000,
        ..cpu(View::Top)
    };
    assert!(matches!(
        render(&mut w, &huge),
        Err(RenderError::BadSize(_))
    ));
    // A region with nothing in it.
    let none = Options {
        region: Some(IBox::new(IVec3::splat(500), IVec3::splat(510))),
        ..cpu(View::Top)
    };
    assert!(matches!(render(&mut w, &none), Err(RenderError::Empty)));
}

#[test]
fn png_roundtrips_to_the_same_pixels() {
    let mut w = world_of(&[(IVec3::ZERO, IVec3::splat(5), "oak_planks")]);
    let r = render(&mut w, &cpu(View::Iso { corner: 0 })).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.png");
    save_png(&r.image, &path).unwrap();
    assert!(!dir.path().join("x.png.tmp").exists());
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!((info.width, info.height), (200, 200));
    assert_eq!(&buf[..info.buffer_size()], &r.image.rgba[..]);
}

#[test]
fn grid_and_axes_add_marks_without_changing_the_scene_size() {
    let mut w = world_of(&[(IVec3::new(-20, 0, -20), IVec3::new(60, 3, 60), "stone")]);
    let plain = render(&mut w, &cpu(View::Top)).unwrap();
    let marked = render(
        &mut w,
        &Options {
            grid: true,
            axes: true,
            ..cpu(View::Top)
        },
    )
    .unwrap();
    assert_ne!(plain.image, marked.image);
    assert_eq!(plain.quads, marked.quads);
    // Axis colors appear.
    let mut red = false;
    for y in 0..200 {
        for x in 0..200 {
            red |= marked.image.pixel(x, y) == [235, 64, 52, 255];
        }
    }
    assert!(red);
}

#[test]
fn slice_shows_one_layer() {
    let mut w = World::new();
    w.fill(
        &Cuboid(IBox::new(IVec3::new(0, 0, 0), IVec3::new(9, 0, 9))),
        &Pattern::Block(block("stone")),
    );
    w.fill(
        &Cuboid(IBox::new(IVec3::new(0, 1, 0), IVec3::new(4, 1, 9))),
        &Pattern::Block(block("gold_block")),
    );
    let bg = [0, 0, 0, 255];
    let l0 = slice_image(&w, 0, None, 100, 100, bg, false, &[]).unwrap();
    let l1 = slice_image(&w, 1, None, 100, 100, bg, false, &[]).unwrap();
    let stone = look(block("stone")).rgb;
    let gold = look(block("gold_block")).rgb;
    assert!(close(l0.pixel(75, 55), stone, 1) && close(l0.pixel(25, 55), stone, 1));
    assert!(close(l1.pixel(25, 55), gold, 1));
    assert_eq!(l1.pixel(75, 55), bg, "air at that height is background");
    let none = slice_image(&World::new(), 0, None, 10, 10, bg, false, &[]);
    assert!(matches!(none, Err(RenderError::Empty)));
}

#[test]
fn rerendering_after_an_edit_meshes_only_what_changed() {
    let mut w = world_of(&[(IVec3::new(0, 0, 0), IVec3::new(63, 15, 63), "stone")]);
    let mut r = Renderer::new();
    let first = r.render(&mut w, &cpu(View::Top)).unwrap();
    assert_eq!(first.meshed_sections, 16);
    w.set(IVec3::new(5, 15, 5), block("gold_block"));
    let again = r.render(&mut w, &cpu(View::Top)).unwrap();
    assert!(again.meshed_sections <= 4, "{}", again.meshed_sections);
    assert_ne!(first.image, again.image);
    let same = r.render(&mut w, &cpu(View::Top)).unwrap();
    assert_eq!(same.meshed_sections, 0);
    assert_eq!(again.image, same.image);
}

#[test]
fn far_views_use_coarser_meshes_and_stay_recognisable() {
    // A speckled slab: lots of single-block rectangles up close.
    let mut w = World::new();
    w.fill(
        &Cuboid(IBox::new(IVec3::ZERO, IVec3::new(255, 15, 255))),
        &mix(&[(block("stone"), 3), (block("dirt"), 1)], 7).unwrap(),
    );
    let small = Options {
        width: 64,
        height: 64,
        ..cpu(View::Top)
    };
    let fine = render(
        &mut w,
        &Options {
            lod: false,
            ..small.clone()
        },
    )
    .unwrap();
    let coarse = render(&mut w, &small).unwrap();
    assert!(coarse.quads < fine.quads);
    // Same overall look (a coarse cell shows its most common block, so a 3:1 mix drifts a little).
    let mean = |i: &Image| {
        let mut s = [0u64; 3];
        for p in i.rgba.as_chunks::<4>().0 {
            for k in 0..3 {
                s[k] += u64::from(p[k]);
            }
        }
        s.map(|v| v as f64 / (i.width * i.height) as f64)
    };
    let (a, b) = (mean(&fine.image), mean(&coarse.image));
    for k in 0..3 {
        assert!((a[k] - b[k]).abs() < 20.0, "{a:?} vs {b:?}");
    }
}

/// Fraction of pixels that differ at all between two pictures.
fn differing(a: &Image, b: &Image) -> f64 {
    let n = a.rgba.len() / 4;
    let bad = a
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.rgba.as_chunks::<4>().0)
        .filter(|(p, q)| p != q)
        .count();
    bad as f64 / n as f64
}

fn stair_row(facing: &str, half: &str) -> World {
    let mut w = world_of(&[(IVec3::new(0, -1, 0), IVec3::new(4, -1, 4), "stone")]);
    for x in 0..5 {
        w.set(
            IVec3::new(x, 0, 2),
            block(&format!("oak_stairs[facing={facing},half={half}]")),
        );
    }
    w
}

#[test]
fn inverted_stair_looks_clearly_different_from_right_stair() {
    let view = cpu(View::Iso { corner: 0 });
    let mut right = stair_row("north", "bottom");
    let mut turned = stair_row("south", "bottom");
    let mut upside_down = stair_row("north", "top");
    let a = render(&mut right, &view).unwrap().image;
    let b = render(&mut turned, &view).unwrap().image;
    let c = render(&mut upside_down, &view).unwrap().image;
    assert!(differing(&a, &b) > 0.01, "{}", differing(&a, &b));
    assert!(differing(&a, &c) > 0.01, "{}", differing(&a, &c));
}

#[test]
fn stair_corners_draw_a_different_shape_than_straight_stairs() {
    let view = cpu(View::Iso { corner: 0 });
    let mut straight = world_of(&[]);
    let mut corner = world_of(&[]);
    straight.set(IVec3::ZERO, block("oak_stairs[facing=north]"));
    corner.set(
        IVec3::ZERO,
        block("oak_stairs[facing=north,shape=outer_left]"),
    );
    let a = render(&mut straight, &view).unwrap().image;
    let b = render(&mut corner, &view).unwrap().image;
    assert!(differing(&a, &b) > 0.005);
}

#[test]
fn connected_fence_ring_draws_arms_between_posts() {
    let build = || {
        let mut w = World::new();
        w.set(IVec3::new(0, 0, 0), block("oak_fence"));
        w.set(IVec3::new(1, 0, 0), block("oak_fence"));
        w
    };
    let view = cpu(View::Top);
    let mut plain = build();
    let mut joined = build();
    assert_eq!(joined.connect(None), 2);
    // The middle of the picture is the boundary between the two posts.
    let gap = render(&mut plain, &view).unwrap().image.pixel(100, 100);
    let arm = render(&mut joined, &view).unwrap().image.pixel(100, 100);
    assert_eq!(gap, [10, 20, 30, 255]);
    assert_ne!(arm, [10, 20, 30, 255]);
}

#[test]
fn markers_highlight_the_exact_projected_cell_even_behind_a_wall() {
    use cantera_world::IssueKind;
    let mut w = world_of(&[
        (IVec3::new(0, 0, 0), IVec3::new(9, 0, 9), "stone"),
        (IVec3::new(0, 1, 6), IVec3::new(9, 4, 6), "stone"),
    ]);
    // A torch with nothing to hold it, hidden from the front by the wall.
    let torch = IVec3::new(4, 3, 4);
    w.set(torch, block("torch"));
    let view = View::Side(Side::South);
    let mut r = Renderer::new();
    let plain = r.render(&mut w, &cpu(view)).unwrap();
    let version = r.scene().version();
    let marked_opts = Options {
        markers: vec![IssueMarker {
            region: IBox::new(torch, torch),
            kind: IssueKind::Unsupported,
        }],
        ..cpu(view)
    };
    let marked = r.render(&mut w, &marked_opts).unwrap();
    assert_eq!(marked.meshed_sections, 0);
    assert_eq!(r.scene().version(), version);

    let bounds = w.bounds().unwrap();
    let cam = camera(&view, &bounds, 200, 200);
    let (x, y, _) = cam.project(torch.as_vec3() + Vec3::splat(0.5)).unwrap();
    let at = (x as u32, y as u32);
    assert!(!close(plain.image.pixel(at.0, at.1), [255, 56, 56], 20));
    assert!(close(marked.image.pixel(at.0, at.1), [255, 56, 56], 2));
    assert_ne!(plain.image, marked.image);

    // The same marker, in a layer picture, only where the layer reaches it.
    let m = &marked_opts.markers;
    let bg = [10, 20, 30, 255];
    let on = slice_image(&w, 3, None, 100, 100, bg, false, m).unwrap();
    let off = slice_image(&w, 3, None, 100, 100, bg, false, &[]).unwrap();
    let far = slice_image(&w, 8, None, 100, 100, bg, false, m).unwrap();
    let far_plain = slice_image(&w, 8, None, 100, 100, bg, false, &[]).unwrap();
    assert_ne!(on, off);
    assert_eq!(far, far_plain);
}

#[test]
fn translucent_blocks_show_what_is_behind_them_in_proportion_to_their_alpha() {
    // A stone wall, then one block of each kind in front of it, seen from the south.
    let pixel_behind = |front: &str| {
        let mut w = world_of(&[(IVec3::new(0, 0, 0), IVec3::new(0, 0, 0), "stone")]);
        w.set(IVec3::new(0, 0, 1), block(front));
        let r = render(&mut w, &cpu(View::Side(Side::South))).unwrap();
        r.image.pixel(100, 100)
    };
    let stone = shaded("stone", 4);
    let plain = pixel_behind("stone");
    assert!(close(plain, shaded("stone", 4), 1));
    let mut spreads = Vec::new();
    for name in ["glass", "oak_leaves", "tinted_glass", "ice"] {
        let p = pixel_behind(name);
        let own = shaded(name, 4);
        // Between the block's own colour and the stone behind it.
        for k in 0..3 {
            let (lo, hi) = (own[k].min(stone[k]), own[k].max(stone[k]));
            assert!(
                (lo..=hi).contains(&p[k]) || (i32::from(p[k]) - i32::from(lo)).abs() <= 2,
                "{name}: channel {k} = {}, between {lo} and {hi}",
                p[k]
            );
        }
        spreads.push((name, p));
    }
    // Glass lets more of the stone through than tinted glass does.
    let dist = |a: [u8; 4], b: [u8; 3]| {
        (0..3)
            .map(|k| (i32::from(a[k]) - i32::from(b[k])).abs())
            .sum::<i32>()
    };
    let of = |n: &str| spreads.iter().find(|(m, _)| *m == n).unwrap().1;
    assert!(dist(of("glass"), stone) < dist(of("tinted_glass"), stone));
}

#[test]
fn render_water_is_translucent() {
    let mut w = world_of(&[
        (IVec3::ZERO, IVec3::new(0, 0, 0), "stone"),
        (IVec3::Y, IVec3::Y, "water[level=7]"),
    ]);
    let image = render(&mut w, &cpu(View::Top)).unwrap().image;
    let p = image.pixel(100, 100);
    let water = look(block("water"));
    let stone = shaded("stone", 2);
    let expected = std::array::from_fn::<_, 3, _>(|k| {
        ((u32::from(water.rgb[k]) * u32::from(water.alpha)
            + u32::from(stone[k]) * (255 - u32::from(water.alpha))
            + 127)
            / 255) as u8
    });
    assert!(close(p, expected, 2), "{p:?} vs {expected:?}");
    let mesh = mesh_section(&w, IVec3::ZERO, 0);
    assert!(mesh
        .free_clear
        .iter()
        .any(|q| q.corners.iter().all(|p| p[1] > 1.0 && p[1] < 1.2)));
}

#[test]
fn render_two_stained_glass_back_to_front() {
    let mut w = world_of(&[
        (IVec3::ZERO, IVec3::ZERO, "stone"),
        (
            IVec3::new(0, 0, 2),
            IVec3::new(0, 0, 2),
            "red_stained_glass",
        ),
        (
            IVec3::new(0, 0, 4),
            IVec3::new(0, 0, 4),
            "blue_stained_glass",
        ),
    ]);
    let p = render(&mut w, &cpu(View::Side(Side::South)))
        .unwrap()
        .image
        .pixel(99, 100);
    let mut expected = shaded("stone", 4);
    for name in ["red_stained_glass", "blue_stained_glass"] {
        let l = look(block(name));
        let c = shaded(name, 4);
        expected = std::array::from_fn(|k| {
            ((u32::from(c[k]) * u32::from(l.alpha)
                + u32::from(expected[k]) * (255 - u32::from(l.alpha))
                + 127)
                / 255) as u8
        });
    }
    assert!(close(p, expected, 2), "{p:?} vs {expected:?}");
}

#[test]
fn render_waterlogged_stairs_has_water() {
    let mut w = World::new();
    w.set(IVec3::ZERO, block("oak_stairs[waterlogged=true]"));
    let mesh = mesh_section(&w, IVec3::ZERO, 0);
    assert!(
        !mesh.free_clear.is_empty(),
        "waterlogged stairs must emit water"
    );
    assert!(!mesh.opaque.is_empty() || !mesh.free_opaque.is_empty());
}

#[test]
fn ambient_occlusion_darkens_concave_corner() {
    let mut w = world_of(&[
        (IVec3::new(0, 0, 0), IVec3::new(2, 0, 2), "stone"),
        (IVec3::new(0, 1, 0), IVec3::new(0, 1, 2), "stone"),
        (IVec3::new(0, 1, 0), IVec3::new(2, 1, 0), "stone"),
    ]);
    let mesh = mesh_section(&w, IVec3::ZERO, 0);
    let corner_quad = mesh
        .opaque
        .iter()
        .find(|q| q.face == 2 && q.min == [1.0, 1.0, 1.0])
        .expect("top face at (1,0,1)");
    assert_eq!(corner_quad.ao[0], 0);
    assert_eq!(corner_quad.ao[2], 3);

    let img = render(&mut w, &cpu(View::Top)).unwrap().image;
    let bounds = w.bounds().unwrap();
    let cam = camera(&View::Top, &bounds, 200, 200);
    let (ix, iy, _) = cam.project(Vec3::new(1.05, 1.0, 1.05)).unwrap();
    let (ox, oy, _) = cam.project(Vec3::new(2.95, 1.0, 2.95)).unwrap();
    let inner = img.pixel(ix as u32, iy as u32);
    let outer = img.pixel(ox as u32, oy as u32);
    assert!(
        inner[0] < outer[0],
        "inner corner {inner:?} should be darker than outer corner {outer:?}"
    );
}
