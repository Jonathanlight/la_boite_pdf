#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::path::{Path, PathBuf};

use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::tool::InputMode;
use pdf_core::workflow::{input_mode, Step, Workflow, WorkflowFile, WorkflowOptions};
use pdf_core::{document, InputFile, RunContext, Tool};
use serde_json::json;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn step(tool: &str, options: serde_json::Value) -> Step {
    Step {
        tool: tool.into(),
        options,
    }
}

fn run(
    o: &WorkflowOptions,
    inputs: &[PathBuf],
    dir: &Path,
) -> pdf_core::Result<Vec<pdf_core::Produced>> {
    Workflow.validate(o)?;
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: dir,
    };
    let inputs: Vec<InputFile> = inputs.iter().map(InputFile::new).collect();
    Workflow.run(&inputs, o, &ctx)
}

fn pages(path: &Path) -> usize {
    document::open(&InputFile::new(path))
        .unwrap()
        .doc
        .get_pages()
        .len()
}

#[test]
fn per_file_steps_keep_original_names() {
    let dir = tempfile::tempdir().unwrap();
    let o = WorkflowOptions {
        name: "Pivoter et numéroter".into(),
        steps: vec![
            step("rotate", json!({ "angle": "90" })),
            step("page_numbers", json!({})),
        ],
    };
    assert_eq!(input_mode(&o), InputMode::PerFile);
    let out = run(
        &o,
        &[fixture("simple.pdf"), fixture("orientations.pdf")],
        dir.path(),
    )
    .unwrap();
    assert_eq!(
        out.iter().map(|p| p.file_name.as_str()).collect::<Vec<_>>(),
        ["simple.pdf", "orientations.pdf"]
    );
    let doc = document::open(&InputFile::new(&out[0].path)).unwrap().doc;
    let first = doc.get_pages()[&1];
    assert_eq!(
        doc.get_dictionary(first)
            .unwrap()
            .get(b"Rotate")
            .unwrap()
            .as_i64()
            .unwrap(),
        90
    );
}

#[test]
fn a_merge_step_joins_the_batch() {
    let dir = tempfile::tempdir().unwrap();
    let o = WorkflowOptions {
        name: String::new(),
        steps: vec![
            step("merge", json!({})),
            step("split", json!({ "mode": "every", "n": 4 })),
        ],
    };
    assert_eq!(input_mode(&o), InputMode::All);
    let out = run(
        &o,
        &[fixture("simple.pdf"), fixture("pages-10.pdf")],
        dir.path(),
    )
    .unwrap();
    // 3 + 10 pages, par paquets de 4.
    assert_eq!(
        out.iter().map(|p| pages(&p.path)).collect::<Vec<_>>(),
        [4, 4, 4, 1]
    );
}

#[test]
fn invalid_workflows_are_rejected() {
    let bad = |steps: Vec<Step>| {
        Workflow
            .validate(&WorkflowOptions {
                name: String::new(),
                steps,
            })
            .is_err()
    };
    assert!(bad(vec![]));
    assert!(bad(vec![step("inexistant", json!({}))]));
    assert!(bad(vec![step("workflow", json!({ "steps": [] }))]));
    assert!(bad(vec![step("rotate", json!({ "angle": "45" }))]));
    assert!(
        bad(vec![
            step("rotate", json!({})),
            step("images_to_pdf", json!({}))
        ]),
        "images en entrée en milieu de flux"
    );
}

#[test]
fn json_round_trip_and_future_versions() {
    let o = WorkflowOptions {
        name: "Archiver".into(),
        steps: vec![step("rotate", json!({ "angle": "180" }))],
    };
    let text = WorkflowFile::to_json(&o);
    assert!(text.contains("\"version\": 1"));
    assert_eq!(WorkflowFile::parse(&text).unwrap(), o);
    assert!(WorkflowFile::parse(&text.replace("\"version\": 1", "\"version\": 99")).is_err());
    assert!(WorkflowFile::parse("{ pas du json").is_err());
}

#[test]
fn signing_the_last_page_of_documents_of_any_length() {
    let dir = tempfile::tempdir().unwrap();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 10"><path d="M0 5h30v5H0z"/></svg>"#;
    let sign = json!({ "placements": [{ "pages": { "kind": "last" }, "x": 0.6, "y": 0.85, "width": 120, "height": 40, "content": { "type": "svg", "svg": svg, "color": "#2440C9" } }] });
    let o = WorkflowOptions {
        name: "Signer".into(),
        steps: vec![step("sign", sign)],
    };
    let out = run(
        &o,
        &[fixture("simple.pdf"), fixture("pages-10.pdf")],
        dir.path(),
    )
    .unwrap();
    for (p, last) in out.iter().zip([3u32, 10]) {
        let doc = document::open(&InputFile::new(&p.path)).unwrap().doc;
        let stamped = |n: u32| {
            String::from_utf8_lossy(&doc.get_page_content(doc.get_pages()[&n])).contains("LbpSig")
        };
        assert!(stamped(last) && !stamped(1), "{}", p.file_name);
    }
    // Référence à la bibliothèque non résolue (hors de l'app) : erreur claire.
    let vault = json!({ "placements": [{ "pages": { "kind": "last" }, "x": 0.6, "y": 0.85, "width": 120, "height": 40, "content": { "type": "vault", "item": "00000000-0000-0000-0000-000000000000", "color": "#2440C9" } }] });
    let err = run(
        &WorkflowOptions {
            name: String::new(),
            steps: vec![step("sign", vault)],
        },
        &[fixture("simple.pdf")],
        dir.path(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("bibliothèque"), "{err}");
}
