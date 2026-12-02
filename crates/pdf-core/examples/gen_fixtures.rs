//! Régénère les fixtures synthétiques de `tests/fixtures`.
//!
//! `cargo run -p pdf-core --example gen_fixtures`
//!
//! Les fixtures qu'on ne peut pas produire honnêtement ici (scan réel,
//! formulaire, PDF signé, RTL, CJK) sont ajoutées à la main au jalon qui en a
//! besoin ; voir `tests/fixtures/README.md`.
#![allow(clippy::expect_used)] // générateur de fixtures, hors app

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use lopdf::content::{Content, Operation};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{
    dictionary, Document, EncryptionState, EncryptionVersion, Object, Permissions, Stream,
};

const A4: (i64, i64) = (595, 842);

struct PageSpec {
    size: (i64, i64),
    label: String,
}

/// Construit un document dont chaque page affiche son libellé. Si
/// `inherited_rotate` est fourni, il est posé sur le nœud /Pages et non sur
/// les pages : c'est un piège classique des outils de rotation.
fn build(pages: &[PageSpec], inherited_rotate: Option<i64>) -> Document {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });

    let mut kids = Vec::with_capacity(pages.len());
    for spec in pages {
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 28.into()]),
                Operation::new("Td", vec![56.into(), (spec.size.1 - 96).into()]),
                Operation::new("Tj", vec![Object::string_literal(spec.label.as_str())]),
                Operation::new("ET", vec![]),
                // Cadre à 36 pt du bord : sert aux tests visuels.
                Operation::new(
                    "re",
                    vec![
                        36.into(),
                        36.into(),
                        (spec.size.0 - 72).into(),
                        (spec.size.1 - 72).into(),
                    ],
                ),
                Operation::new("S", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(
            dictionary! {},
            content.encode().expect("encodage du contenu"),
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), spec.size.0.into(), spec.size.1.into()],
            "Contents" => content_id,
        });
        kids.push(page_id.into());
    }

    let mut pages_dict = dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => i64::try_from(pages.len()).expect("nombre de pages"),
        "Resources" => resources_id,
    };
    if let Some(r) = inherited_rotate {
        pages_dict.set("Rotate", r);
    }
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set(
        "ID",
        Object::Array(vec![
            Object::string_literal("laboitepdf-fixture-id-0001"),
            Object::string_literal("laboitepdf-fixture-id-0001"),
        ]),
    );
    doc.compress();
    doc
}

/// Contrat d'une page : libellés, trait dessiné, soulignés tapés et champ
/// de signature AcroForm vide. Sert à l'aimantage.
fn contract() -> Document {
    let mut doc = build(
        &[PageSpec {
            size: A4,
            label: "Contrat de test".into(),
        }],
        None,
    );
    let page_id = doc.get_pages()[&1];
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let text = |x: i64, y: i64, s: &[u8]| {
        vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![x.into(), y.into()]),
            Operation::new(
                "Tj",
                vec![Object::String(s.to_vec(), lopdf::StringFormat::Literal)],
            ),
            Operation::new("ET", vec![]),
        ]
    };
    let mut ops = Vec::new();
    ops.extend(text(72, 300, b"Signature du bailleur :"));
    // Trait dessiné sous le libellé (220 pt de long).
    ops.push(Operation::new("m", vec![72.into(), 250.into()]));
    ops.push(Operation::new("l", vec![292.into(), 250.into()]));
    ops.push(Operation::new("S", vec![]));
    ops.extend(text(330, 300, b"Lu et approuv\xe9, le ____________"));
    let content_id = doc.add_object(Stream::new(
        dictionary! {},
        Content { operations: ops }.encode().expect("contenu"),
    ));
    let field = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig",
        "T" => Object::string_literal("Signature1"),
        "Rect" => vec![330.into(), 160.into(), 530.into(), 220.into()],
        "P" => page_id,
        "F" => 4,
    });
    let acroform = doc.add_object(dictionary! { "Fields" => vec![field.into()] });
    let catalog_id = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .expect("catalogue");
    doc.get_dictionary_mut(catalog_id)
        .expect("catalogue")
        .set("AcroForm", acroform);
    let page = doc.get_dictionary_mut(page_id).expect("page");
    let first = page.get(b"Contents").expect("contenu").clone();
    page.set("Contents", vec![first, content_id.into()]);
    page.set("Annots", vec![field.into()]);
    page.set(
        "Resources",
        dictionary! { "Font" => dictionary! { "F1" => font } },
    );
    doc
}

fn numbered(n: usize, size: (i64, i64)) -> Vec<PageSpec> {
    (1..=n)
        .map(|i| PageSpec {
            size,
            label: format!("Page {i}"),
        })
        .collect()
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    fs::create_dir_all(&dir).expect("dossier des fixtures");

    let mut simple = build(&numbered(3, A4), None);
    simple.save(dir.join("simple.pdf")).expect("simple.pdf");

    let mut orientations = build(
        &[
            PageSpec {
                size: A4,
                label: "Portrait".into(),
            },
            PageSpec {
                size: (A4.1, A4.0),
                label: "Paysage".into(),
            },
            PageSpec {
                size: A4,
                label: "Portrait 2".into(),
            },
        ],
        None,
    );
    orientations
        .save(dir.join("orientations.pdf"))
        .expect("orientations.pdf");

    let mut inherited = build(&numbered(2, A4), Some(90));
    inherited
        .save(dir.join("inherited-rotate.pdf"))
        .expect("inherited-rotate.pdf");

    let mut contract = contract();
    contract
        .save(dir.join("contract.pdf"))
        .expect("contract.pdf");

    let mut ten = build(&numbered(10, A4), None);
    ten.save(dir.join("pages-10.pdf")).expect("pages-10.pdf");

    let mut big = build(&numbered(500, A4), None);
    big.save(dir.join("pages-500.pdf")).expect("pages-500.pdf");

    // AES-256, mot de passe utilisateur « secret », propriétaire « owner ».
    let mut enc = build(&numbered(2, A4), None);
    let key = [7u8; 32];
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: "owner",
        user_password: "secret",
        permissions: Permissions::all(),
    })
    .expect("état de chiffrement");
    enc.encrypt(&state).expect("chiffrement");
    enc.save(dir.join("encrypted-aes256.pdf"))
        .expect("encrypted-aes256.pdf");

    // PDF tronqué au milieu puis complété par des octets aléatoires.
    let bytes = fs::read(dir.join("simple.pdf")).expect("relecture");
    let mut corrupted = bytes[..bytes.len() / 2].to_vec();
    corrupted.extend_from_slice(b"\x00\xff garbage endobj trailer << /Root 99 0 R >>");
    fs::write(dir.join("corrupted.pdf"), corrupted).expect("corrupted.pdf");

    fs::write(dir.join("not-a-pdf.pdf"), b"Ceci est un fichier texte.\n").expect("not-a-pdf.pdf");

    println!("fixtures écrites dans {}", dir.display());
}
