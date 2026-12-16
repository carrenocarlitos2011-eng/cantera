use cantera_core::{
    catalog::BlockCatalog, convert, install_catalog, ConvertOptions, FillMode, NoReport,
    PaletteSource, SizeSpec,
};
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    if let Some(jar) = std::env::var_os("CANTERA_TEST_JAR") {
        let catalog = BlockCatalog::from_client(&[PathBuf::from(jar)], &[], &NoReport)
            .expect("load client catalog");
        // Catalog loading and its one-time measurement happen before the
        // conversion interval, like a client catalog already active in the UI.
        black_box(catalog.measured_colors());
        install_catalog(catalog);
    }
    let input = std::env::var_os("CANTERA_HELMET_GLB")
        .map(PathBuf::from)
        .expect("set CANTERA_HELMET_GLB to DamagedHelmet.glb");
    let output = std::env::temp_dir().join("cantera-convert-helmet-bench.schem");
    let options = ConvertOptions {
        input,
        output,
        size: SizeSpec::Size(128),
        up: None,
        fill: FillMode::Hollow,
        interior: None,
        palette: PaletteSource::Preset("all".into()),
        block: None,
        mc_version: None,
        colors: None,
        dither: false,
        slopes: false,
        glass: false,
    };

    for iteration in 1..=3 {
        let start = Instant::now();
        let summary = convert(black_box(&options), &NoReport).expect("conversion succeeds");
        println!(
            "iteration {iteration}: {:?} ({:?})",
            start.elapsed(),
            summary.size
        );
    }
}
