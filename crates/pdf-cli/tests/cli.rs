//! Tests d'intégration de la CLI : on lance le vrai binaire.
#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_laboitepdf"))
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn qpdf_check(path: &Path) {
    qpdf_check_with(path, None);
}

fn qpdf_check_with(path: &Path, password: Option<&str>) {
    // qpdf --check est exécuté quand qpdf est installé (toujours en CI).
    let mut cmd = Command::new("qpdf");
    if let Some(p) = password {
        cmd.arg(format!("--password={p}"));
    }
    match cmd.arg("--check").arg(path).output() {
        Ok(out) => assert!(
            out.status.success(),
            "qpdf --check a échoué sur {} : {}",
            path.display(),
            String::from_utf8_lossy(&out.stdout)
        ),
        Err(_) if std::env::var_os("LABOITEPDF_REQUIRE_QPDF").is_some() => {
            panic!("qpdf requis mais introuvable")
        }
        Err(_) => eprintln!("qpdf absent : vérification ignorée"),
    }
}

#[test]
fn tools_lists_rotate() {
    let out = bin().arg("tools").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("rotate"));
}

#[test]
fn rotate_batch_reports_per_file_and_outputs_are_valid() {
    let dir = tempfile::tempdir().unwrap();
    let out = bin()
        .args(["--json", "rotate", "--options", r#"{"angle":"90"}"#, "-o"])
        .arg(dir.path())
        .arg(fixture("simple.pdf"))
        .arg(fixture("corrupted.pdf"))
        .output()
        .unwrap();
    // Un fichier en échec : code 1, mais l'autre est bien produit.
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(r#""type":"task_failed""#), "{stdout}");

    let produced = dir.path().join("simple_pivote.pdf");
    assert!(produced.exists());
    let doc = lopdf::Document::load(&produced).unwrap();
    assert_eq!(doc.get_pages().len(), 3);
    qpdf_check(&produced);
}

#[test]
fn password_is_read_from_stdin_and_never_echoed() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = bin()
        .args(["rotate", "--password-stdin", "-o"])
        .arg(dir.path())
        .arg(fixture("encrypted-aes256.pdf"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("LABOITEPDF_LOG", "trace")
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"secret\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let all = [out.stdout, out.stderr].concat();
    assert!(!String::from_utf8_lossy(&all).contains("secret"));
    let produced = dir.path().join("encrypted-aes256_pivote.pdf");
    assert!(produced.exists());
    // La protection d'origine est conservée par défaut.
    if Command::new("qpdf").arg("--version").output().is_ok() {
        assert!(!Command::new("qpdf")
            .arg("--check")
            .arg(&produced)
            .output()
            .unwrap()
            .status
            .success());
    }
    qpdf_check_with(&produced, Some("secret"));
}

#[test]
fn invalid_options_fail_cleanly() {
    let out = bin()
        .args(["rotate", "--options", r#"{"angle":"45"}"#])
        .arg(fixture("simple.pdf"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("options invalides"));
}

#[test]
fn unknown_tool_is_reported() {
    let out = bin().args(["nope", "a.pdf"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn run_executes_an_exported_workflow() {
    let dir = tempfile::tempdir().unwrap();
    let flow = dir.path().join("flux.json");
    std::fs::write(&flow, r#"{ "version": 1, "name": "Fusionner puis pivoter", "steps": [ { "tool": "merge" }, { "tool": "rotate", "options": { "angle": "180" } } ] }"#).unwrap();
    let out = bin()
        .arg("run")
        .arg(&flow)
        .arg("-o")
        .arg(dir.path())
        .arg(fixture("simple.pdf"))
        .arg(fixture("pages-10.pdf"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let produced: Vec<PathBuf> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "pdf"))
        .collect();
    assert_eq!(produced.len(), 1, "{produced:?}");
    let doc = lopdf::Document::load(&produced[0]).unwrap();
    assert_eq!(doc.get_pages().len(), 13);
    qpdf_check(&produced[0]);

    // Flux invalide : erreur lisible, code 2.
    std::fs::write(&flow, r#"{ "steps": [ { "tool": "inexistant" } ] }"#).unwrap();
    let out = bin()
        .arg("run")
        .arg(&flow)
        .arg(fixture("simple.pdf"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("inexistant"));
}
