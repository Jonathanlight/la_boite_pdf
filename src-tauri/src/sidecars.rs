//! Détection des composants externes au démarrage. Chaque composant est
//! cherché d'abord dans les ressources de l'app (installé avec elle),
//! puis dans le PATH du système. Aucun n'est obligatoire pour démarrer :
//! les outils qui en dépendent sont désactivés, avec une explication.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct SidecarStatus {
    pub id: &'static str,
    pub found: bool,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub bundled: bool,
    /// Outils qui en dépendent.
    pub used_by: &'static [&'static str],
}

struct Spec {
    id: &'static str,
    exe: &'static str,
    version_arg: &'static str,
    used_by: &'static [&'static str],
}

const SPECS: &[Spec] = &[
    Spec {
        id: "qpdf",
        exe: "qpdf",
        version_arg: "--version",
        used_by: &["protect", "unlock", "repair", "compress"],
    },
    Spec {
        id: "tesseract",
        exe: "tesseract",
        version_arg: "--version",
        used_by: &["ocr", "pdf_to_word"],
    },
    Spec {
        id: "libreoffice",
        exe: if cfg!(windows) {
            "soffice.exe"
        } else {
            "soffice"
        },
        version_arg: "--version",
        used_by: &["word_to_pdf", "powerpoint_to_pdf", "excel_to_pdf"],
    },
];

fn exe_name(exe: &str) -> String {
    if cfg!(windows) && !exe.ends_with(".exe") {
        format!("{exe}.exe")
    } else {
        exe.to_owned()
    }
}

fn in_path(exe: &str) -> Option<PathBuf> {
    let name = exe_name(exe);
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(&name))
            .find(|p| p.is_file())
    })
}

/// Emplacements usuels hors PATH (LibreOffice ne s'y ajoute pas).
fn well_known(id: &str) -> Vec<PathBuf> {
    match id {
        "libreoffice" if cfg!(target_os = "macos") => {
            vec!["/Applications/LibreOffice.app/Contents/MacOS/soffice".into()]
        }
        "libreoffice" if cfg!(windows) => vec![
            r"C:\Program Files\LibreOffice\program\soffice.exe".into(),
            r"C:\Program Files (x86)\LibreOffice\program\soffice.exe".into(),
        ],
        _ => vec![],
    }
}

/// Emplacements d'un composant embarqué dans `resources/sidecars/` (voir
/// `scripts/fetch-sidecars.*`).
fn bundled_candidates(root: &Path, spec: &Spec) -> Vec<PathBuf> {
    let exe = exe_name(spec.exe);
    let dir = root.join(spec.id);
    let mut c = vec![
        dir.join(&exe),
        dir.join("bin").join(&exe),
        dir.join("program").join(&exe),
    ];
    if spec.id == "libreoffice" {
        c.push(root.join("LibreOffice.app/Contents/MacOS/soffice"));
    }
    c
}

fn version_of(path: &Path, arg: &str) -> Option<String> {
    let out = Command::new(path).arg(arg).output().ok()?;
    let text = String::from_utf8_lossy(if out.stdout.is_empty() {
        &out.stderr
    } else {
        &out.stdout
    })
    .into_owned();
    text.lines().next().map(|l| l.trim().to_owned())
}

pub fn detect(resource_dir: Option<&Path>) -> Vec<SidecarStatus> {
    SPECS
        .iter()
        .map(|spec| {
            let bundled = resource_dir.and_then(|r| {
                bundled_candidates(&r.join("sidecars"), spec)
                    .into_iter()
                    .find(|p| p.is_file())
            });
            let found = bundled.clone().or_else(|| {
                in_path(spec.exe).or_else(|| well_known(spec.id).into_iter().find(|p| p.is_file()))
            });
            SidecarStatus {
                id: spec.id,
                found: found.is_some(),
                version: found
                    .as_deref()
                    .and_then(|p| version_of(p, spec.version_arg)),
                bundled: bundled.is_some(),
                path: found,
                used_by: spec.used_by,
            }
        })
        .collect()
}
