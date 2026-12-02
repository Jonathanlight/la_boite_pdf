#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use pdf_core::document::{self, page_rotation};
use pdf_core::jobs::{JobEvent, JobQueue, JobRequest};
use pdf_core::output::OutputSettings;
use pdf_core::progress::{CancelToken, NoProgress};
use pdf_core::secret::Password;
use pdf_core::tools::{self, rotate};
use pdf_core::workspace::TempWorkspace;
use pdf_core::{Error, InputFile, RunContext, Tool};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn rotations(path: &Path) -> Vec<i64> {
    let pdf = document::open(&InputFile::new(path)).unwrap();
    pdf.doc
        .get_pages()
        .values()
        .map(|id| page_rotation(&pdf.doc, *id))
        .collect()
}

#[test]
fn malformed_inputs_give_readable_errors() {
    for name in ["corrupted.pdf", "not-a-pdf.pdf"] {
        let err = document::open(&InputFile::new(fixture(name))).err();
        assert!(
            matches!(err, Some(Error::MalformedPdf { .. })),
            "{name}: {err:?}"
        );
    }
    let missing = document::open(&InputFile::new(fixture("absent.pdf"))).err();
    assert!(matches!(missing, Some(Error::Io { .. })));
}

#[test]
fn encrypted_pdf_requires_the_right_password() {
    let path = fixture("encrypted-aes256.pdf");
    assert!(matches!(
        document::open(&InputFile::new(&path)).err(),
        Some(Error::PasswordRequired { .. })
    ));
    assert!(matches!(
        document::open(&InputFile::new(&path).with_password(Password::new("faux"))).err(),
        Some(Error::WrongPassword { .. })
    ));
    let ok = document::open(&InputFile::new(&path).with_password(Password::new("secret"))).unwrap();
    assert!(ok.was_encrypted);
    assert_eq!(ok.doc.get_pages().len(), 2);
}

#[test]
fn error_messages_never_contain_the_password() {
    let path = fixture("encrypted-aes256.pdf");
    let input = InputFile::new(&path).with_password(Password::new("mot-de-passe-temoin"));
    let err = document::open(&input).err().unwrap();
    assert!(!err.to_string().contains("mot-de-passe-temoin"));
    assert!(!format!("{err:?}").contains("mot-de-passe-temoin"));
    assert!(!format!("{input:?}").contains("mot-de-passe-temoin"));
    assert!(!serde_json::to_string(&input)
        .unwrap()
        .contains("mot-de-passe-temoin"));
}

#[test]
fn rotate_respects_inherited_rotation_and_selection() {
    let scratch = tempfile::tempdir().unwrap();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &CancelToken::new(),
        scratch: scratch.path(),
    };

    let inherited = rotate::Rotate
        .run(
            &[InputFile::new(fixture("inherited-rotate.pdf"))],
            &rotate::RotateOptions::default(),
            &ctx,
        )
        .unwrap();
    assert_eq!(rotations(&inherited[0].path), vec![180, 180]);

    let opts: rotate::RotateOptions =
        serde_json::from_str(r#"{"angle":"270","pages":{"kind":"landscape"}}"#).unwrap();
    let out = rotate::Rotate
        .run(&[InputFile::new(fixture("orientations.pdf"))], &opts, &ctx)
        .unwrap();
    assert_eq!(rotations(&out[0].path), vec![0, 270, 0]);
}

#[test]
fn cancelled_run_stops() {
    let scratch = tempfile::tempdir().unwrap();
    let cancel = CancelToken::new();
    cancel.cancel();
    let ctx = RunContext {
        progress: &NoProgress,
        cancel: &cancel,
        scratch: scratch.path(),
    };
    let r = rotate::Rotate.run(
        &[InputFile::new(fixture("simple.pdf"))],
        &Default::default(),
        &ctx,
    );
    assert!(matches!(r, Err(Error::Cancelled)));
}

fn collect_until_finished(rx: &mpsc::Receiver<JobEvent>) -> Vec<JobEvent> {
    let mut events = Vec::new();
    loop {
        let ev = rx.recv_timeout(Duration::from_secs(30)).expect("événement");
        let done = matches!(ev, JobEvent::JobFinished { .. });
        events.push(ev);
        if done {
            return events;
        }
    }
}

#[test]
fn job_queue_isolates_per_file_failures_and_never_overwrites() {
    let base = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let queue = JobQueue::new(TempWorkspace::new(Some(base.path())).unwrap(), 2).unwrap();
    let (tx, rx) = mpsc::channel();
    let tx = parking_lot::Mutex::new(tx);
    let sink = Arc::new(move |e: JobEvent| {
        let _ = tx.lock().send(e);
    });

    let req = JobRequest {
        tool: tools::find("rotate").unwrap(),
        inputs: vec![
            InputFile::new(fixture("simple.pdf")),
            InputFile::new(fixture("corrupted.pdf")),
            InputFile::new(fixture("encrypted-aes256.pdf")),
            InputFile::new(fixture("pages-500.pdf")),
        ],
        options: serde_json::json!({ "angle": "180" }),
        output: OutputSettings {
            dir: Some(out_dir.path().to_path_buf()),
            suffix: None,
            zip: false,
            keep_protection: true,
        },
    };
    queue.submit(req, sink).unwrap();
    let events = collect_until_finished(&rx);

    let failed: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            JobEvent::TaskFailed { error, .. } => Some(error.code),
            _ => None,
        })
        .collect();
    assert_eq!(failed.len(), 2, "{events:?}");
    assert!(failed.contains(&"malformed_pdf"));
    assert!(failed.contains(&"password_required"));

    match events.last() {
        Some(JobEvent::JobFinished {
            succeeded, failed, ..
        }) => assert_eq!((*succeeded, *failed), (2, 2)),
        other => panic!("{other:?}"),
    }
    assert!(out_dir.path().join("simple_pivote.pdf").exists());
    assert!(out_dir.path().join("pages-500_pivote.pdf").exists());
    assert_eq!(
        rotations(&out_dir.path().join("simple_pivote.pdf")),
        vec![180; 3]
    );

    // Deuxième passage : aucun écrasement.
    let (tx, rx) = mpsc::channel();
    let tx = parking_lot::Mutex::new(tx);
    let req = JobRequest {
        tool: tools::find("rotate").unwrap(),
        inputs: vec![InputFile::new(fixture("simple.pdf"))],
        options: serde_json::Value::Null,
        output: OutputSettings {
            dir: Some(out_dir.path().to_path_buf()),
            suffix: None,
            zip: false,
            keep_protection: true,
        },
    };
    queue
        .submit(
            req,
            Arc::new(move |e| {
                let _ = tx.lock().send(e);
            }),
        )
        .unwrap();
    collect_until_finished(&rx);
    assert!(out_dir.path().join("simple_pivote (2).pdf").exists());

    // Le dossier de travail est vide après les tâches.
    let leftovers = std::fs::read_dir(queue.workspace()).unwrap().count();
    assert_eq!(leftovers, 0);
}

#[test]
fn invalid_options_are_rejected_before_queueing() {
    let base = tempfile::tempdir().unwrap();
    let queue = JobQueue::new(TempWorkspace::new(Some(base.path())).unwrap(), 1).unwrap();
    let req = JobRequest {
        tool: tools::find("rotate").unwrap(),
        inputs: vec![InputFile::new(fixture("simple.pdf"))],
        options: serde_json::json!({ "angle": "45" }),
        output: OutputSettings::default(),
    };
    let r = queue.submit(req, Arc::new(|_| {}));
    assert!(matches!(r, Err(Error::InvalidOptions(_))));
}

#[test]
fn inspect_reports_basic_info() {
    let info = document::inspect(&InputFile::new(fixture("pages-500.pdf"))).unwrap();
    assert_eq!(info.page_count, 500);
    assert!(!info.encrypted);
    assert!(!info.has_digital_signature);
}
