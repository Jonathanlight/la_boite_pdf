//! Fichiers ouverts avec l'app : association `.pdf`, « Ouvrir avec »,
//! dépôt sur l'icône, actions rapides du menu contextuel
//! (`laboitepdf-app --action compress a.pdf b.pdf`).
//!
//! Au démarrage, la demande est gardée jusqu'à ce que l'interface la
//! réclame ; ensuite (seconde instance, ouverture sous macOS), elle est
//! envoyée par l'événement `open-files`.

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::grants::Grants;

pub const OPEN_EVENT: &str = "open-files";

/// Actions rapides proposées par l'intégration système.
const ACTIONS: [&str; 8] = [
    "sign",
    "edit",
    "merge",
    "compress",
    "protect",
    "organize",
    "pdf_to_word",
    "pdf_to_images",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct OpenRequest {
    pub action: Option<String>,
    pub files: Vec<PathBuf>,
}

#[derive(Default)]
pub struct LaunchState {
    pending: Mutex<Option<OpenRequest>>,
    ready: Mutex<bool>,
}

/// Lit `[--action outil] fichiers…` (arguments inconnus ignorés).
pub fn parse(args: &[String], cwd: Option<&std::path::Path>) -> OpenRequest {
    let mut req = OpenRequest::default();
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "--action" {
            req.action = it.next().filter(|x| ACTIONS.contains(&x.as_str())).cloned();
        } else if a.starts_with('-') {
            continue; // -psn_… (macOS) et autres options
        } else {
            let p = PathBuf::from(a.strip_prefix("file://").unwrap_or(a));
            let p = match cwd {
                Some(dir) if p.is_relative() => dir.join(p),
                _ => p,
            };
            if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
                req.files.push(p);
            }
        }
    }
    req
}

/// Autorise les fichiers, puis les transmet à l'interface (ou les garde).
pub fn deliver(app: &AppHandle, req: OpenRequest) {
    if req.files.is_empty() && req.action.is_none() {
        return;
    }
    if let Some(grants) = app.try_state::<Arc<Grants>>() {
        grants.grant(req.files.iter().cloned());
        for f in &req.files {
            grants.add_recent(f);
        }
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    let Some(state) = app.try_state::<Arc<LaunchState>>() else {
        return;
    };
    if *state.ready.lock() {
        let _ = app.emit(OPEN_EVENT, &req);
    } else {
        *state.pending.lock() = Some(req);
    }
}

/// Appelée par l'interface une fois prête : renvoie la demande de
/// démarrage, puis les suivantes arriveront par événement.
#[tauri::command]
pub fn launch_request(state: State<'_, Arc<LaunchState>>) -> Option<OpenRequest> {
    *state.ready.lock() = true;
    state.pending.lock().take()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn arguments_are_parsed_and_filtered() {
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("a.pdf");
        std::fs::write(&pdf, b"%PDF-1.4").unwrap();
        std::fs::write(dir.path().join("b.txt"), b"x").unwrap();
        let args: Vec<String> = [
            "app",
            "-psn_0_123",
            "--action",
            "compress",
            "a.pdf",
            "b.txt",
            "absent.pdf",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let req = parse(&args, Some(dir.path()));
        assert_eq!(req.action.as_deref(), Some("compress"));
        assert_eq!(req.files, vec![pdf]);
        let bad: Vec<String> = ["app", "--action", "rm"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(parse(&bad, None).action, None);
    }
}
