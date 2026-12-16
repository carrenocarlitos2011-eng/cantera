use cantera_core::model::{fluid_of, mesh_fluid, Face, Fluid, RenderLayer};
use glam::IVec3;
use proptest::prelude::*;

fn top(level: u8) -> cantera_core::model::BakedQuad {
    mesh_fluid(Fluid::Water, level, |_| None)
        .into_iter()
        .find(|q| q.cull == Some(Face::Up))
        .unwrap()
}
#[test]
fn source_block_height_is_8_over_9() {
    assert!(top(0).pos.iter().all(|v| (v[1] - 8.0 / 9.0).abs() < 1e-5));
}
#[test]
fn falling_water_full_height() {
    assert!(top(8).pos.iter().all(|v| v[1] == 1.0));
}
#[test]
fn corner_height_averages_neighbors() {
    let q = mesh_fluid(Fluid::Water, 0, |p| {
        (p == IVec3::X).then_some((Fluid::Water, 4, false))
    })
    .into_iter()
    .find(|q| q.cull == Some(Face::Up))
    .unwrap();
    assert!(q
        .pos
        .iter()
        .filter(|v| v[0] == 1.0)
        .all(|v| (v[1] - 2.0 / 3.0).abs() < 1e-5));
}
#[test]
fn water_above_hides_top_face() {
    assert!(!mesh_fluid(Fluid::Water, 0, |p| (p == IVec3::Y).then_some((
        Fluid::Water,
        0,
        false
    )))
    .iter()
    .any(|q| q.cull == Some(Face::Up)));
}
#[test]
fn same_fluid_hides_shared_side() {
    assert!(!mesh_fluid(Fluid::Water, 0, |p| (p == IVec3::X).then_some((
        Fluid::Water,
        0,
        false
    )))
    .iter()
    .any(|q| q.cull == Some(Face::East)));
}
#[test]
fn water_next_to_lava_draws_both() {
    for (a, b) in [(Fluid::Water, Fluid::Lava), (Fluid::Lava, Fluid::Water)] {
        assert!(
            mesh_fluid(a, 0, |p| (p == IVec3::X).then_some((b, 0, false)))
                .iter()
                .any(|q| q.cull == Some(Face::East))
        );
    }
}
#[test]
fn waterlogged_counts_as_source() {
    assert_eq!(
        fluid_of("minecraft:oak_stairs[waterlogged=true]"),
        Some((Fluid::Water, 0))
    );
}
#[test]
fn kelp_is_water() {
    assert_eq!(fluid_of("minecraft:kelp[age=2]"), Some((Fluid::Water, 0)));
}
#[test]
fn flow_texture_when_sloped() {
    assert!(mesh_fluid(Fluid::Water, 0, |p| (p == IVec3::X).then_some((
        Fluid::Water,
        4,
        false
    )))
    .iter()
    .find(|q| q.cull == Some(Face::Up))
    .unwrap()
    .texture
    .ends_with("water_flow"));
}
#[test]
fn water_tinted_lava_not() {
    for (f, t, l) in [
        (Fluid::Water, Some(0), RenderLayer::Translucent),
        (Fluid::Lava, None, RenderLayer::Solid),
    ] {
        assert!(mesh_fluid(f, 0, |_| None)
            .iter()
            .all(|q| q.tint == t && q.layer == l));
    }
}
proptest! { #[test] fn fluid_quads_in_cell(level in any::<u8>(), x in any::<u8>()) { for q in mesh_fluid(Fluid::Water,level, |p| (p == IVec3::X).then_some((Fluid::Water,x,false))) { for v in q.pos { for c in v { prop_assert!((0.0..=1.0).contains(&c)); } } } } }
