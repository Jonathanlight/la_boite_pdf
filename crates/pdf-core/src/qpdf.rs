//! qpdf en processus séparé : chiffrement, déchiffrement, réparation,
//! optimisation de la structure.
//!
//! Les mots de passe ne passent jamais par la ligne de commande (visible
//! dans `ps`) : tous les arguments sont transmis sur l'entrée standard
//! (`qpdf @-`), un par ligne.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use zeroize::Zeroizing;

use crate::error::{Error, Result};

static CONFIGURED: OnceLock<PathBuf> = OnceLock::new();

/// Chemin de qpdf fourni par l'application (composant embarqué). Sans
/// effet s'il a déjà été fixé.
pub fn set_path(path: PathBuf) {
    let _ = CONFIGURED.set(path);
}

fn exe() -> &'static str {
    if cfg!(windows) {
        "qpdf.exe"
    } else {
        "qpdf"
    }
}

pub fn locate() -> Result<PathBuf> {
    if let Some(p) = CONFIGURED.get().filter(|p| p.is_file()) {
        return Ok(p.clone());
    }
    if let Some(p) = std::env::var_os("LABOITEPDF_QPDF")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Ok(p);
    }
    let from_path = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(exe()))
            .find(|p| p.is_file())
    });
    from_path
        .or_else(|| {
            [
                "/opt/homebrew/bin/qpdf",
                "/usr/local/bin/qpdf",
                "/usr/bin/qpdf",
            ]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
        })
        .ok_or_else(|| Error::MissingComponent("qpdf".into()))
}

#[derive(Debug, Default)]
pub struct QpdfRun {
    /// Avertissements de qpdf (réparations effectuées, objets perdus…),
    /// sans les chemins de fichiers.
    pub warnings: Vec<String>,
}

/// Exécute qpdf avec `args` transmis par l'entrée standard. Code 0 :
/// succès ; 3 : succès avec avertissements ; 2 : erreur.
pub fn run(args: &[String]) -> Result<QpdfRun> {
    let qpdf = locate()?;
    if args.iter().any(|a| a.contains('\n')) {
        return Err(Error::InvalidOptions(
            "retour à la ligne interdit dans un argument".into(),
        ));
    }
    let mut child = Command::new(&qpdf)
        .arg("@-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::io(&qpdf, e))?;
    {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Internal("entrée de qpdf".into()))?;
        let payload = Zeroizing::new(args.join("\n") + "\n");
        stdin
            .write_all(payload.as_bytes())
            .map_err(|e| Error::io(&qpdf, e))?;
    }
    let out = child.wait_with_output().map_err(|e| Error::io(&qpdf, e))?;
    let text =
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            // « WARNING: /chemin/fichier.pdf (offset 12): message » → message
            let l = l
                .trim_start_matches("WARNING:")
                .trim_start_matches("qpdf:")
                .trim();
            match l.split_once("): ").or_else(|| l.split_once(".pdf: ")) {
                Some((_, msg)) => msg.to_owned(),
                None => l.to_owned(),
            }
        })
        .collect();
    match out.status.code() {
        Some(0) | Some(3) => Ok(QpdfRun { warnings: lines }),
        _ => {
            let joined = lines.join(" ; ");
            if joined.contains("invalid password") {
                Err(Error::WrongPassword {
                    path: "document".into(),
                })
            } else {
                Err(Error::MalformedPdf {
                    path: "document".into(),
                    detail: joined,
                })
            }
        }
    }
}

/// Arguments de mot de passe d'entrée (le mot de passe lui-même est passé
/// sur l'entrée standard avec les autres arguments).
pub fn password_args(password: Option<&str>) -> Vec<String> {
    password
        .map(|p| vec![format!("--password={p}")])
        .unwrap_or_default()
}

pub fn path_arg(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Permissions {
    pub print: bool,
    pub print_high: bool,
    pub copy: bool,
    pub modify: bool,
    pub annotate: bool,
    pub forms: bool,
    pub assemble: bool,
}

impl Default for Permissions {
    fn default() -> Self {
        Permissions {
            print: true,
            print_high: true,
            copy: true,
            modify: true,
            annotate: true,
            forms: true,
            assemble: true,
        }
    }
}

impl Permissions {
    /// Lit le champ `/P` d'un dictionnaire de chiffrement (ISO 32000, table 22).
    pub fn from_p(p: i64) -> Self {
        let bit = |n: u32| p & (1 << (n - 1)) != 0;
        Permissions {
            print: bit(3),
            modify: bit(4),
            copy: bit(5),
            annotate: bit(6),
            forms: bit(9),
            assemble: bit(11),
            print_high: bit(12),
        }
    }

    fn args(&self) -> Vec<String> {
        let yn = |b: bool| if b { "y" } else { "n" };
        vec![
            format!(
                "--print={}",
                if !self.print {
                    "none"
                } else if self.print_high {
                    "full"
                } else {
                    "low"
                }
            ),
            format!("--modify-other={}", yn(self.modify)),
            format!("--extract={}", yn(self.copy)),
            format!("--annotate={}", yn(self.annotate)),
            format!("--form={}", yn(self.forms)),
            format!("--assemble={}", yn(self.assemble)),
        ]
    }
}

/// Chiffre `input` en AES-256 vers `output`.
pub fn encrypt(
    input: &Path,
    input_password: Option<&str>,
    output: &Path,
    user: &str,
    owner: &str,
    perms: Permissions,
) -> Result<QpdfRun> {
    let mut args = vec![path_arg(input)];
    args.extend(password_args(input_password));
    args.push("--encrypt".into());
    args.push(format!("--user-password={user}"));
    args.push(format!("--owner-password={owner}"));
    args.push("--bits=256".into());
    args.extend(perms.args());
    args.push("--".into());
    args.push(path_arg(output));
    let args = Zeroizing::new(args);
    run(&args)
}

/// Retire le chiffrement (le mot de passe est exigé).
pub fn decrypt(input: &Path, password: &str, output: &Path) -> Result<QpdfRun> {
    let args = Zeroizing::new(vec![
        path_arg(input),
        format!("--password={password}"),
        "--decrypt".into(),
        path_arg(output),
    ]);
    run(&args)
}
