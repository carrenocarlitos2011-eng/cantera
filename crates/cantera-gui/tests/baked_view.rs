use std::{collections::HashMap, sync::Arc};

use cantera_core::model::{fallback, BakedModel, Face};
use cantera_gui::view::mesher::{mesh_chunk, section_of, Quad, Voxels, SECTION_CELLS, SIDE};
use glam::IVec3;

#[derive(Default)]
struct Scene {
    cells: HashMap<IVec3, u32>,
    models: HashMap<u32, Arc<BakedModel>>,
}

impl Voxels for Scene {
    fn section_keys(&self) -> Vec<IVec3> {
        self.cells.keys().map(|p| section_of(*p)).collect()
    }

    fn read_section(&self, key: IVec3, out: &mut [u32; SECTION_CELLS]) -> bool {
        for (i, cell) in out.iter_mut().enumerate() {
            let p =
                key * SIDE + IVec3::new((i & 15) as i32, (i >> 8) as i32, ((i >> 4) & 15) as i32);
            *cell = self.block(p);
        }
        out.iter().any(|&id| id != 0)
    }

    fn block(&self, p: IVec3) -> u32 {
        self.cells.get(&p).copied().unwrap_or(0)
    }

    fn model(&self, block: u32) -> Option<Arc<BakedModel>> {
        self.models.get(&block).cloned()
    }
}

#[test]
fn full_cubes_still_greedy_merge() {
    let mut scene = Scene::default();
    scene
        .models
        .insert(1, Arc::new(fallback("minecraft:stone")));
    for x in 0..4 {
        for z in 0..4 {
            scene.cells.insert(IVec3::new(x, 0, z), 1);
        }
    }
    assert_eq!(mesh_chunk(&scene, IVec3::ZERO).len(), 6);
}

#[test]
fn free_quads_emitted_for_non_cube() {
    let mut scene = Scene::default();
    let model = Arc::new(fallback("minecraft:poppy"));
    let expected = model.quads.len();
    scene.models.insert(1, model);
    scene.cells.insert(IVec3::ZERO, 1);
    assert_eq!(
        mesh_chunk(&scene, IVec3::ZERO)
            .iter()
            .filter(|q| matches!(q, Quad::Free { .. }))
            .count(),
        expected
    );
}

#[test]
fn cull_against_occluding_neighbor() {
    let mut scene = Scene::default();
    let mut slab = fallback("minecraft:oak_slab[type=bottom]");
    slab.quads
        .iter_mut()
        .find(|q| q.normal == [0., -1., 0.])
        .unwrap()
        .cull = Some(Face::Down);
    scene.models.insert(2, Arc::new(slab));
    scene.cells.insert(IVec3::ZERO, 1);
    scene.cells.insert(IVec3::Y, 2);
    let quads = mesh_chunk(&scene, IVec3::ZERO);
    assert_eq!(quads.len(), 10);

    scene
        .models
        .insert(2, Arc::new(fallback("minecraft:oak_slab[type=top]")));
    let quads = mesh_chunk(&scene, IVec3::ZERO);
    assert!(quads
        .iter()
        .any(|q| matches!(q, Quad::Box(b) if b.cell == IVec3::ZERO && b.face == 2)));
}

#[test]
fn section_boundary_mixed_fallback() {
    let mut scene = Scene::default();
    scene
        .models
        .insert(2, Arc::new(fallback("minecraft:stone")));
    scene.cells.insert(IVec3::new(15, 0, 0), 2);
    scene.cells.insert(IVec3::new(16, 0, 0), 1);
    assert_eq!(
        mesh_chunk(&scene, IVec3::ZERO).len() + mesh_chunk(&scene, IVec3::X).len(),
        10
    );
}
