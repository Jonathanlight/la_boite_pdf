#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer
#![cfg(feature = "pades")]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pdf_core::pades::identity::{load_pkcs12, open_container};
use pdf_core::pades::pdf::{sign_pdf, verify_pdf, CertSignOptions};
use pdf_core::pades::selfsigned;
use pdf_core::tools::sign::{Content, PageTarget, Placement};
use pdf_core::Error;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn p12(name: &str) -> Vec<u8> {
    std::fs::read(fixture(&format!("certs/{name}"))).unwrap()
}

fn opts() -> CertSignOptions {
    CertSignOptions {
        reason: Some("Approbation du contrat".into()),
        location: Some("Lyon".into()),
        contact: None,
        appearance: vec![],
    }
}

#[test]
fn reads_modern_and_legacy_pkcs12() {
    for name in ["rsa-aes.p12", "ec-aes.p12", "rsa-legacy.p12"] {
        let id = load_pkcs12(&p12(name), "test-p12").unwrap_or_else(|e| panic!("{name}: {e}"));
        let cn = id.cert.tbs_certificate.subject.to_string();
        assert!(cn.contains("Test"), "{name}: {cn}");
    }
}

#[test]
fn wrong_pkcs12_password_is_reported() {
    for name in ["rsa-aes.p12", "rsa-legacy.p12"] {
        let r = load_pkcs12(&p12(name), "mauvais");
        assert!(
            matches!(r, Err(Error::WrongPassword { .. })),
            "{name}: {r:?}"
        );
    }
    assert!(load_pkcs12(b"pas un p12", "x").is_err());
}

#[test]
fn signed_pdf_verifies_and_tampering_is_detected() {
    let original = std::fs::read(fixture("simple.pdf")).unwrap();
    for name in ["rsa-aes.p12", "ec-aes.p12"] {
        let id = load_pkcs12(&p12(name), "test-p12").unwrap();
        let signed = sign_pdf(&original, &id, &opts(), SystemTime::now()).unwrap();
        assert_eq!(
            &signed[..original.len()],
            original.as_slice(),
            "mise à jour incrémentale"
        );

        let reports = verify_pdf(&signed).unwrap();
        assert_eq!(reports.len(), 1, "{name}");
        let r = &reports[0];
        assert!(r.intact, "{name}: {r:?}");
        assert!(r.covers_whole_file);
        assert_eq!(r.reason.as_deref(), Some("Approbation du contrat"));
        assert_eq!(r.sub_filter.as_deref(), Some("ETSI.CAdES.detached"));
        assert_eq!(r.certificate_in_validity, Some(true));
        let signer = r.signer.as_ref().unwrap();
        assert!(signer.self_signed && signer.test_certificate);

        // Un seul octet modifié dans une plage signée.
        let mut tampered = signed.clone();
        let i = original.len() / 2;
        tampered[i] = tampered[i].wrapping_add(1);
        let r = &verify_pdf(&tampered).unwrap()[0];
        assert!(!r.intact, "{name}: altération non détectée");

        // Ajout après la signature (ici une signature visuelle incrémentale).
        let mut appended = signed.clone();
        appended.extend_from_slice(b"\n% ajout\n");
        let r = &verify_pdf(&appended).unwrap()[0];
        assert!(r.intact && !r.covers_whole_file, "{name}: {r:?}");
    }
}

#[test]
fn visible_appearance_and_second_signature() {
    let original = std::fs::read(fixture("contract.pdf")).unwrap();
    let id = load_pkcs12(&p12("rsa-aes.p12"), "test-p12").unwrap();
    let mut o = opts();
    o.appearance = vec![
        Placement {
            pages: PageTarget::Page { page: 1 },
            x: 0.1,
            y: 0.7,
            width: 160.0,
            height: 50.0,
            rotation: 0.0,
            opacity: None,
            multiply: false,
            content: Content::Svg {
                svg: r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 30"><path d="M0 20Q25 0 50 20T100 20V30H0Z"/></svg>"#.into(),
                color: "#2440C9".into(),
                keep_colors: false,
            },
        },
        Placement {
            pages: PageTarget::Page { page: 1 },
            x: 0.1,
            y: 0.77,
            width: 160.0,
            height: 10.0,
            rotation: 0.0,
            opacity: None,
            multiply: false,
            content: Content::Text { text: "Signé numériquement par Test RSA".into(), color: "#000000".into() },
        },
    ];
    let once = sign_pdf(&original, &id, &o, SystemTime::now()).unwrap();
    // Le champ de signature existant (vide) du contrat ne compte pas.
    assert_eq!(verify_pdf(&once).unwrap().len(), 1);

    let ec = load_pkcs12(&p12("ec-aes.p12"), "test-p12").unwrap();
    let twice = sign_pdf(&once, &ec, &opts(), SystemTime::now()).unwrap();
    let reports = verify_pdf(&twice).unwrap();
    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|r| r.intact), "{reports:?}");
    // La première signature ne couvre plus tout le fichier, la seconde oui.
    assert_eq!(reports.iter().filter(|r| r.covers_whole_file).count(), 1);
}

#[test]
fn generated_test_identity_signs_and_needs_its_password() {
    let container =
        selfsigned::generate_with_iterations("Jonathan K", "mot-de-passe", 1000).unwrap();
    assert!(matches!(
        open_container(&container, "faux-pass"),
        Err(Error::WrongPassword { .. })
    ));
    let id = open_container(&container, "mot-de-passe").unwrap();
    let pdf = std::fs::read(fixture("simple.pdf")).unwrap();
    let signed = sign_pdf(&pdf, &id, &opts(), SystemTime::now()).unwrap();
    let r = &verify_pdf(&signed).unwrap()[0];
    assert!(r.intact);
    let signer = r.signer.as_ref().unwrap();
    assert_eq!(signer.common_name, "Jonathan K");
    assert!(signer.test_certificate);
}

#[test]
fn encrypted_and_unsigned_documents() {
    let enc = std::fs::read(fixture("encrypted-aes256.pdf")).unwrap();
    let id = load_pkcs12(&p12("ec-aes.p12"), "test-p12").unwrap();
    assert!(matches!(
        sign_pdf(&enc, &id, &opts(), SystemTime::now()),
        Err(Error::InvalidOptions(_))
    ));
    let plain = std::fs::read(fixture("simple.pdf")).unwrap();
    assert!(verify_pdf(&plain).unwrap().is_empty());
}
