use cantera_core::{
    catalog::{install, BlockCatalog},
    NoReport,
};
use cantera_world::BlockId;
use std::{io::Write, sync::Mutex};
use zip::write::SimpleFileOptions;

static INSTALL_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn parse_accepts_jar_block_after_install() {
    let _guard = INSTALL_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client.jar");
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    for (name, contents) in [
        ("version.json", r#"{"id":"26.3","world_version":4950}"#),
        (
            "assets/minecraft/blockstates/copper_lantern_new.json",
            r#"{"variants":{"facing=north":{"model":"x"},"facing=south":{"model":"x"}}}"#,
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(contents.as_bytes()).unwrap();
    }
    zip.finish().unwrap();

    install(BlockCatalog::from_client(&[path], &[], &NoReport).unwrap());
    assert!(BlockId::parse("copper_lantern_new[facing=south]").is_ok());
    assert!(BlockId::parse("copper_lantern_new[facing=east]").is_err());
    install(BlockCatalog::bundled());
}
