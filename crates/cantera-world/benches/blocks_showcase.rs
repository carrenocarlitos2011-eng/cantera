use cantera_core::registry::BlockRegistry;
use cantera_render::mesh_section;
use cantera_world::{BlockId, IVec3, World};
use criterion::{criterion_group, criterion_main, Criterion};

fn showcase() -> World {
    let mut world = World::new();
    for (i, block) in BlockRegistry::bundled().blocks.iter().enumerate() {
        let id = block.id.strip_prefix("minecraft:").unwrap_or(&block.id);
        if let Ok(block) = BlockId::parse(id) {
            let x = (i % 64) as i32;
            let z = (i / 64) as i32;
            world.set(IVec3::new(x, 0, z), block);
        }
    }
    world
}

fn benches(c: &mut Criterion) {
    let world = showcase();
    let keys = world.section_keys();
    c.bench_function("blocks_showcase_mesh", |b| {
        b.iter(|| {
            for &key in &keys {
                std::hint::black_box(mesh_section(&world, key, 0));
            }
        })
    });
}

criterion_group!(blocks_showcase, benches);
criterion_main!(blocks_showcase);
