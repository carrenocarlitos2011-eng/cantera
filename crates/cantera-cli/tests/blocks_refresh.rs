use assert_cmd::Command;
use cantera_core::{registry::BlockRegistry, BlockTable};
use std::path::Path;

fn fake_jar(path: &Path) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("version.json", options).unwrap();
    zip.write_all(br#"{"id":"1.20","world_version":3463}"#)
        .unwrap();
    zip.start_file("assets/minecraft/blockstates/stone.json", options)
        .unwrap();
    zip.write_all(br#"{"variants":{"":{"model":"minecraft:block/stone"}}}"#)
        .unwrap();
    zip.start_file("assets/minecraft/models/block/stone.json", options)
        .unwrap();
    zip.write_all(
        br#"{"parent":"minecraft:block/cube_all","textures":{"all":"minecraft:block/stone"}}"#,
    )
    .unwrap();
    zip.start_file("assets/minecraft/textures/block/stone.png", options)
        .unwrap();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 2, image::Rgba([100, 100, 100, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    zip.write_all(&png.into_inner()).unwrap();
    zip.finish().unwrap();
}

fn refresh(jar: &Path, data_dir: &Path) -> assert_cmd::Command {
    let mut command = Command::cargo_bin("cantera").unwrap();
    command
        .args(["blocks", "refresh", "--jar"])
        .arg(jar)
        .args(["--data-dir"])
        .arg(data_dir);
    command
}

#[test]
fn refresh_writes_both_tables() {
    let temp = tempfile::tempdir().unwrap();
    let jar = temp.path().join("client.jar");
    fake_jar(&jar);
    let data_dir = temp.path().join("data");

    refresh(&jar, &data_dir).assert().success();

    let states = std::fs::read_to_string(data_dir.join("block_states.json")).unwrap();
    let colors = std::fs::read_to_string(data_dir.join("blocks.json")).unwrap();
    let registry = BlockRegistry::from_json(&states).unwrap();
    let table = BlockTable::from_json(&colors).unwrap();
    assert!(registry.get("minecraft:stone").is_some());
    assert!(table.get("minecraft:stone").is_some());
}

#[test]
fn refresh_is_deterministic() {
    let temp = tempfile::tempdir().unwrap();
    let jar = temp.path().join("client.jar");
    fake_jar(&jar);
    let first = temp.path().join("first");
    let second = temp.path().join("second");

    refresh(&jar, &first).assert().success();
    refresh(&jar, &second).assert().success();

    for filename in ["block_states.json", "blocks.json"] {
        assert_eq!(
            std::fs::read(first.join(filename)).unwrap(),
            std::fs::read(second.join(filename)).unwrap(),
            "{filename} should be deterministic"
        );
    }
}

#[test]
fn refresh_refuses_overwrite_without_force() {
    let temp = tempfile::tempdir().unwrap();
    let jar = temp.path().join("client.jar");
    fake_jar(&jar);
    let data_dir = temp.path().join("data");
    std::fs::create_dir_all(&data_dir).unwrap();
    let states_path = data_dir.join("block_states.json");
    let colors_path = data_dir.join("blocks.json");
    std::fs::write(&states_path, "keep states").unwrap();
    std::fs::write(&colors_path, "keep colors").unwrap();

    refresh(&jar, &data_dir)
        .assert()
        .failure()
        .stderr(predicates::str::contains("already exists"));

    assert_eq!(std::fs::read_to_string(states_path).unwrap(), "keep states");
    assert_eq!(std::fs::read_to_string(colors_path).unwrap(), "keep colors");
}
