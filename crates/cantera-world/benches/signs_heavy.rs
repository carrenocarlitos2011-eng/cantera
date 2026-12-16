use cantera_core::version::latest;
use cantera_render::mesh_section;
use cantera_world::{sign, BlockId, IVec3, World};
use std::time::{Duration, Instant};

const SIGNS: i32 = 10_000;

fn worlds() -> (World, World) {
    let mut signs = World::new();
    let mut stone = World::new();
    let stone_id = BlockId::parse("stone").unwrap();
    let version = latest().data_version;
    for i in 0..SIGNS {
        let pos = IVec3::new(i % 100, 1, i / 100);
        let text = format!("Cartel {i:05}");
        signs.set(pos, BlockId::parse("oak_sign[rotation=0]").unwrap());
        signs.set_entity(pos, sign(&[&text], false, "black", false, version).unwrap());
        stone.set(pos, stone_id);
    }
    assert_eq!(signs.entity_count(), SIGNS as usize);
    (signs, stone)
}

fn mesh(world: &World) -> Duration {
    let keys = world.section_keys();
    let start = Instant::now();
    let mut quads = 0;
    for key in keys {
        quads += mesh_section(world, key, 0).quad_count();
    }
    std::hint::black_box(quads);
    start.elapsed()
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort_unstable();
    values[values.len() / 2]
}

fn main() {
    let (signs, stone) = worlds();
    let sign_times: Vec<_> = (0..3).map(|_| mesh(&signs)).collect();
    let stone_times: Vec<_> = (0..3).map(|_| mesh(&stone)).collect();
    let sign_median = median(sign_times.clone());
    let stone_median = median(stone_times.clone());
    let ratio = sign_median.as_secs_f64() / stone_median.as_secs_f64();
    println!("signs_heavy: signs={sign_times:?}, median={sign_median:.3?}; stone={stone_times:?}, median={stone_median:.3?}; ratio={:.1}%", ratio * 100.0);
    assert!(
        ratio <= 1.15,
        "sign meshing is {:.1}% slower than stone (limit 15%)",
        (ratio - 1.0) * 100.0
    );
}
