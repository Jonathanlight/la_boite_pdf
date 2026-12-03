#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer
#![cfg(feature = "pdfium")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::tools::intelligence::{
    Summarize, SummarizeOptions, SummaryLength, Translate, TranslateOptions,
};
use pdf_core::{raster, InputFile, RunContext, Tool};

fn pdfium() -> bool {
    match raster::init(None) {
        Ok(_) => true,
        Err(e) if std::env::var_os("LABOITEPDF_REQUIRE_PDFIUM").is_some() => panic!("{e}"),
        Err(_) => false,
    }
}

/// Faux Ollama : « traduit » chaque segment <<n>> en le préfixant de [EN],
/// et résume en renvoyant « RÉSUMÉ ».
fn fake_ollama() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in l.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut len = 0;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let req: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let prompt = req["prompt"].as_str().unwrap_or_default();
            let answer = if prompt.contains("<<1>>") {
                prompt
                    .lines()
                    .filter(|l| l.starts_with("<<"))
                    .map(|l| l.replacen(">> ", ">> [EN] ", 1))
                    .collect::<Vec<_>>()
                    .join("\n")
            } else if req["system"]
                .as_str()
                .unwrap_or_default()
                .contains("translator")
            {
                format!("[EN] {prompt}")
            } else {
                "RÉSUMÉ".to_owned()
            };
            let out = serde_json::json!({ "response": answer }).to_string();
            let _ = s.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{out}",
                    out.len()
                )
                .as_bytes(),
            );
        }
    });
    port
}

fn plain_pdf(dir: &Path) -> PathBuf {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let mut ops = vec![];
    for (i, (size, text)) in [
        (20, "Contrat de location"),
        (12, "Le locataire paie le loyer chaque mois."),
        (12, "Le bail dure trois ans."),
    ]
    .iter()
    .enumerate()
    {
        ops.extend([
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), (*size).into()]),
            Operation::new("Td", vec![60.into(), (760 - 40 * i as i64).into()]),
            Operation::new("Tj", vec![Object::string_literal(*text)]),
            Operation::new("ET", vec![]),
        ]);
    }
    let c = doc.add_object(Stream::new(
        dictionary! {},
        Content { operations: ops }.encode().unwrap(),
    ));
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c, "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } } });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
        ),
    );
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", cat);
    let path = dir.join("bail.pdf");
    doc.save(&path).unwrap();
    path
}

#[test]
fn translation_replaces_text_in_place() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let port = fake_ollama();
    let src = plain_pdf(dir.path());
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    let o = TranslateOptions {
        model: "fake".into(),
        target: "English".into(),
        port,
    };
    Translate.validate(&o).unwrap();
    let out = Translate.run(&[InputFile::new(&src)], &o, &ctx).unwrap();
    assert!(
        !out[0].warnings.contains(&"translation_overlaid".to_owned()),
        "{:?}",
        out[0].warnings
    );
    let text = raster::page_texts(&InputFile::new(&out[0].path))
        .unwrap()
        .concat();
    assert!(
        text.contains("[EN] Contrat de location") && text.contains("[EN] Le bail dure trois ans."),
        "{text}"
    );
    // Le texte d'origine a été retiré, pas seulement recouvert.
    assert_eq!(text.matches("Le bail dure").count(), 1, "{text}");
}

#[test]
fn summary_is_written_as_markdown() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let port = fake_ollama();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    let o = SummarizeOptions {
        model: "fake".into(),
        length: SummaryLength::KeyPoints,
        language: "français".into(),
        port,
    };
    let out = Summarize
        .run(&[InputFile::new(plain_pdf(dir.path()))], &o, &ctx)
        .unwrap();
    let md = std::fs::read_to_string(&out[0].path).unwrap();
    assert!(
        md.starts_with("# bail") && md.contains("RÉSUMÉ") && md.contains("modèle local (fake)"),
        "{md}"
    );
    assert_eq!(out[0].file_name, "bail.md");

    // Ollama absent : composant manquant, message clair.
    let free = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let err = Summarize
        .run(
            &[InputFile::new(plain_pdf(dir.path()))],
            &SummarizeOptions { port: free, ..o },
            &ctx,
        )
        .unwrap_err();
    assert_eq!(err.code(), "missing_component");
}

#[test]
fn rewrite_replaces_only_the_chosen_block() {
    if !pdfium() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let src = plain_pdf(dir.path());
    let pages = pdf_core::layout::analyze(&InputFile::new(&src), false).unwrap();
    let k = pages[0].blocks.iter().position(|b| matches!(b, pdf_core::layout::Block::Paragraph { spans } if spans.iter().any(|s| s.text.contains("loyer")))).unwrap();
    let f = pages[0].frames[k];
    let o = pdf_core::tools::intelligence::RewriteOptions {
        edits: vec![pdf_core::tools::intelligence::BlockEdit {
            page: 1,
            rect: f.rect,
            size: f.size,
            heading: false,
            text: "Le loyer est payé le 5 de chaque mois.".into(),
        }],
    };
    let tool = pdf_core::tools::intelligence::Rewrite;
    tool.validate(&o).unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir.path(),
    };
    let out = tool.run(&[InputFile::new(&src)], &o, &ctx).unwrap();
    let text = raster::page_texts(&InputFile::new(&out[0].path))
        .unwrap()
        .concat();
    assert!(
        text.contains("payé le 5")
            && !text.contains("chaque mois.Le locataire")
            && !text.contains("paie le loyer"),
        "{text}"
    );
    assert!(
        text.contains("Contrat de location") && text.contains("Le bail dure trois ans."),
        "{text}"
    );
    assert!(tool
        .validate(&pdf_core::tools::intelligence::RewriteOptions::default())
        .is_err());
}
