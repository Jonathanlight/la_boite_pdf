//! Produit des PDF signés en PAdES à partir des certificats de test, pour
//! les faire valider par un outil tiers (pyHanko, en CI).
//!
//! `cargo run -p pdf-core --features pades --example pades_sample -- <dossier>`
#![allow(clippy::expect_used)] // outil de test, hors app

use std::path::Path;
use std::time::SystemTime;

use pdf_core::pades::identity::load_pkcs12;
use pdf_core::pades::pdf::{sign_pdf, CertSignOptions};

fn main() {
    let out = std::env::args().nth(1).expect("dossier de sortie");
    let out = Path::new(&out);
    std::fs::create_dir_all(out).expect("dossier");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let pdf = std::fs::read(fixtures.join("simple.pdf")).expect("simple.pdf");
    for name in ["rsa-aes", "ec-aes", "rsa-legacy"] {
        let p12 = std::fs::read(fixtures.join(format!("certs/{name}.p12"))).expect("p12");
        let id = load_pkcs12(&p12, "test-p12").expect("identité");
        let opts = CertSignOptions {
            reason: Some("Validation tierce".into()),
            location: Some("CI".into()),
            ..Default::default()
        };
        let signed = sign_pdf(&pdf, &id, &opts, SystemTime::now()).expect("signature");
        std::fs::write(out.join(format!("{name}.pdf")), signed).expect("écriture");
    }
    println!("PDF signés écrits dans {}", out.display());
}
