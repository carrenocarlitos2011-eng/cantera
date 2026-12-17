use cantera_render::mesh::{FreeQuad, Mesh};
use std::io::Write;

#[test]
fn client_model_emits_free_geometry_at_full_detail() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client.jar");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for (name, data) in [
        ("version.json", r#"{"id":"1.21.11","world_version":4671}"#),
        (
            "assets/minecraft/blockstates/stone_stairs.json",
            r#"{"variants":{"":{"model":"block/test_stairs"}}}"#,
        ),
        (
            "assets/minecraft/models/block/test_stairs.json",
            r##"{"textures":{"all":"block/test"},"elements":[{"from":[0,0,0],"to":[16,8,16],"faces":{"up":{"texture":"#all"}}}]}"##,
        ),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let catalog =
        cantera_core::catalog::BlockCatalog::from_client(&[path], &[], &cantera_core::NoReport)
            .unwrap();
    cantera_core::catalog::install(catalog);
    let mut world = cantera_world::World::new();
    world.set(
        glam::IVec3::ZERO,
        cantera_world::BlockId::parse("stone_stairs").unwrap(),
    );
    let mesh = cantera_render::mesh::mesh_section(&world, glam::IVec3::ZERO, 0);
    let coarse = cantera_render::mesh::mesh_section(&world, glam::IVec3::ZERO, 1);
    cantera_core::catalog::install(cantera_core::catalog::BlockCatalog::bundled());
    assert!(
        !mesh.free_opaque.is_empty(),
        "client model must produce free quads"
    );
    assert!(mesh.opaque.is_empty(), "legacy boxes must not be emitted");
    assert!(coarse.free_opaque.is_empty());
}

#[test]
fn free_quads_count_as_mesh_geometry() {
    let mut mesh = Mesh::default();
    mesh.free_opaque.push(FreeQuad {
        corners: [[0.0; 3]; 4],
        normal: [0.0, 1.0, 0.0],
        rgba: [255, 0, 0, 255],
        layer: cantera_core::model::RenderLayer::Solid,
        ao: [3; 4],
        emission: 0,
    });
    assert_eq!(mesh.quad_count(), 1);
    mesh.free_clear.push(FreeQuad {
        corners: [[0.0; 3]; 4],
        normal: [0.0, 1.0, 0.0],
        rgba: [255, 0, 0, 128],
        layer: cantera_core::model::RenderLayer::Translucent,
        ao: [3; 4],
        emission: 0,
    });
    assert_eq!(mesh.quad_count(), 2);
}
