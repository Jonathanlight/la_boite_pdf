use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::tool::Produced;

/// Réglages de sortie, communs à tous les outils.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputSettings {
    /// Dossier de destination. `None` : à côté du fichier source.
    pub dir: Option<PathBuf>,
    /// Suffixe ajouté au nom. `None` : suffixe par défaut de l'outil.
    pub suffix: Option<String>,
    /// Plusieurs fichiers produits par un même document : une archive ZIP.
    pub zip: bool,
    /// Rechiffrer les sorties d'un PDF protégé avec le même mot de passe.
    pub keep_protection: bool,
}

impl Default for OutputSettings {
    fn default() -> Self {
        OutputSettings {
            dir: None,
            suffix: None,
            zip: false,
            keep_protection: true,
        }
    }
}

/// Regroupe des fichiers produits dans une archive ZIP (dans le dossier de
/// travail). Les noms en double sont numérotés.
pub fn zip_produced(
    produced: &[Produced],
    scratch: &Path,
    archive_name: String,
) -> Result<Produced> {
    use std::io::Write as _;
    let dest = scratch.join(format!("{}.zip", uuid::Uuid::new_v4()));
    let file = fs::File::create(&dest).map_err(|e| Error::io(&dest, e))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut used = std::collections::HashSet::new();
    for p in produced {
        let mut name = sanitize_component(&p.file_name);
        let mut n = 2;
        while !used.insert(name.clone()) {
            let path = Path::new(&p.file_name);
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let ext = path
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            name = sanitize_component(&format!("{stem} ({n}){ext}"));
            n += 1;
        }
        zip.start_file(name, opts)
            .map_err(|e| Error::Internal(e.to_string()))?;
        let bytes = fs::read(&p.path).map_err(|e| Error::io(&p.path, e))?;
        zip.write_all(&bytes).map_err(|e| Error::io(&dest, e))?;
        let _ = fs::remove_file(&p.path);
    }
    zip.finish().map_err(|e| Error::Internal(e.to_string()))?;
    let mut warnings: Vec<String> = produced
        .iter()
        .flat_map(|p| p.warnings.iter().cloned())
        .collect();
    warnings.sort();
    warnings.dedup();
    Ok(Produced {
        path: dest,
        file_name: archive_name,
        warnings,
        report: None,
    })
}

/// Déplace un fichier produit vers sa destination finale. Ne remplace
/// jamais un fichier existant : en cas de collision, on ajoute ` (2)`,
/// ` (3)`…
///
/// `source_dir` est le dossier de l'original, utilisé quand aucun dossier
/// de sortie n'est configuré.
pub fn finalize(
    produced: &Produced,
    settings: &OutputSettings,
    default_suffix: &str,
    source_dir: &Path,
) -> Result<PathBuf> {
    let dir = settings.dir.as_deref().unwrap_or(source_dir);
    fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;

    let suffix = settings.suffix.as_deref().unwrap_or(default_suffix);
    let suffix = sanitize_component(suffix);
    let name = Path::new(&produced.file_name);
    let stem = name
        .file_stem()
        .map(|s| sanitize_component(&s.to_string_lossy()))
        .unwrap_or_else(|| "document".to_owned());
    let ext = name
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    let dest = reserve_unique(dir, &format!("{stem}{suffix}"), &ext)?;
    move_into(&produced.path, &dest)?;
    Ok(dest)
}

/// Crée atomiquement un fichier vide portant un nom libre, pour qu'aucun
/// autre processus ne puisse prendre ce nom entre-temps.
fn reserve_unique(dir: &Path, base: &str, ext: &str) -> Result<PathBuf> {
    for n in 1..10_000u32 {
        let file_name = if n == 1 {
            format!("{base}{ext}")
        } else {
            format!("{base} ({n}){ext}")
        };
        let candidate = dir.join(file_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(candidate, e)),
        }
    }
    Err(Error::Internal(format!(
        "aucun nom libre pour « {base}{ext} » dans {}",
        dir.display()
    )))
}

/// Remplace le fichier réservé par le fichier produit. Le renommage est
/// atomique sur un même volume ; sinon on copie.
fn move_into(from: &Path, reserved: &Path) -> Result<()> {
    if fs::rename(from, reserved).is_ok() {
        return Ok(());
    }
    fs::copy(from, reserved).map_err(|e| {
        let _ = fs::remove_file(reserved);
        Error::io(reserved, e)
    })?;
    let _ = fs::remove_file(from);
    Ok(())
}

/// Retire les séparateurs de chemin et les caractères interdits sous
/// Windows, pour qu'un suffixe ne puisse pas faire écrire ailleurs.
fn sanitize_component(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn produced(dir: &Path, name: &str) -> Produced {
        let path = dir.join(format!("tmp-{name}"));
        fs::write(&path, b"%PDF-1.7 test").unwrap_or_default();
        Produced {
            path,
            file_name: name.to_owned(),
            warnings: vec![],
            report: None,
        }
    }

    #[test]
    fn never_overwrites_existing_files() -> Result<()> {
        let scratch = tempfile::tempdir().map_err(|e| Error::io("tmp", e))?;
        let out = tempfile::tempdir().map_err(|e| Error::io("tmp", e))?;
        let original = out.path().join("contrat.pdf");
        fs::write(&original, b"original").map_err(|e| Error::io(&original, e))?;

        let settings = OutputSettings {
            dir: None,
            suffix: Some(String::new()),
            zip: false,
            keep_protection: true,
        };
        let p = produced(scratch.path(), "contrat.pdf");
        let dest = finalize(&p, &settings, "_x", out.path())?;

        assert_eq!(dest, out.path().join("contrat (2).pdf"));
        assert_eq!(fs::read(&original).ok(), Some(b"original".to_vec()));
        Ok(())
    }

    #[test]
    fn applies_suffix_and_strips_path_separators() -> Result<()> {
        let scratch = tempfile::tempdir().map_err(|e| Error::io("tmp", e))?;
        let out = tempfile::tempdir().map_err(|e| Error::io("tmp", e))?;
        let settings = OutputSettings {
            dir: Some(out.path().to_path_buf()),
            suffix: Some("/../_signe".into()),
            zip: false,
            keep_protection: true,
        };
        let p = produced(scratch.path(), "devis.pdf");
        let dest = finalize(&p, &settings, "_x", Path::new("/nonexistent"))?;
        assert_eq!(dest, out.path().join("devis_..__signe.pdf"));
        assert!(!p.path.exists());
        Ok(())
    }
}
