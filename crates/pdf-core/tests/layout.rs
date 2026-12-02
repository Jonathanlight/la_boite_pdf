#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer
#![cfg(feature = "pdfium")]

use std::path::{Path, PathBuf};

use pdf_core::layout::{analyze, Block};
use pdf_core::{markdown, raster, InputFile};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn pdfium() -> bool {
    match raster::init(None) {
        Ok(_) => true,
        Err(e) if std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_some() => panic!("{e}"),
        Err(_) => false,
    }
}

fn md(name: &str) -> String {
    let pages = analyze(&InputFile::new(fixture(name)), false).unwrap();
    markdown::render(&pages, &|p, i| format!("images/{p}-{i}.png"))
}

#[test]
fn report_structure_is_rebuilt() {
    if !pdfium() {
        return;
    }
    let md = md("layout-report.pdf");
    assert!(md.starts_with("# Rapport trimestriel\n"), "{md}");
    assert!(md.contains("du **troisième trimestre**."));
    assert!(md.contains("## Points clés\n\n- Chiffre d'affaires en hausse de 12 %\n- Marge stable\n- Trois nouveaux clients\n"), "{md}");
    assert!(md.contains("| Région | T2 | T3 | Écart |\n| --- | --- | --- | --- |\n| Nord | 1 200 | 1 350 | +12,5 % |"), "{md}");
}

#[test]
fn two_columns_and_borderless_table() {
    if !pdfium() {
        return;
    }
    let md = md("layout-columns.pdf");
    let order: Vec<usize> = [
        "GAUCHE-DEBUT",
        "GAUCHE-FIN",
        "DROITE-DEBUT",
        "DROITE-FIN",
        "# Facture",
    ]
    .iter()
    .map(|m| md.find(m).unwrap())
    .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}\n{md}");
    assert!(
        md.contains("| Cartouche encre | 2 | 32,90 | 65,80 |"),
        "{md}"
    );
    let pages = analyze(&InputFile::new(fixture("layout-columns.pdf")), false).unwrap();
    assert_eq!(pages[0].blocks.len(), pages[0].frames.len());
    // Les paragraphes d'une colonne restent entiers.
    let paragraphs = pages[0]
        .blocks
        .iter()
        .filter(|b| matches!(b, Block::Paragraph { .. }))
        .count();
    assert_eq!(paragraphs, 4);
}
