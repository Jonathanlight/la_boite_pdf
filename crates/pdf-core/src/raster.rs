//! Rastérisation et extraction de texte via PDFium, chargé dynamiquement.
//!
//! Ordre de recherche de la bibliothèque :
//! 1. le dossier passé à [`init`] (ressources de l'app) ;
//! 2. la variable d'environnement `LABOITEPDF_PDFIUM_DIR` ;
//! 3. le dossier de l'exécutable ;
//! 4. `vendor/pdfium/<plateforme>/lib` du dépôt (développement).

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pdfium_render::prelude::*;

use crate::error::{Error, Result};
use crate::tool::InputFile;

static PDFIUM: OnceLock<std::result::Result<Pdfium, String>> = OnceLock::new();

fn vendor_dir() -> PathBuf {
    let platform = if cfg!(target_os = "macos") {
        "mac-univ"
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "win-arm64"
    } else if cfg!(target_os = "windows") {
        "win-x64"
    } else if cfg!(target_arch = "aarch64") {
        "linux-arm64"
    } else {
        "linux-x64"
    };
    let lib = if cfg!(target_os = "windows") {
        "bin"
    } else {
        "lib"
    };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/pdfium")
        .join(platform)
        .join(lib)
}

fn candidates(explicit: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    dirs.extend(explicit.map(Path::to_path_buf));
    dirs.extend(std::env::var_os("LABOITEPDF_PDFIUM_DIR").map(PathBuf::from));
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        dirs.push(exe_dir);
    }
    dirs.push(vendor_dir());
    dirs
}

/// Charge PDFium une fois pour tout le processus. Les appels suivants
/// renvoient l'instance déjà chargée, quel que soit `lib_dir`.
pub fn init(lib_dir: Option<&Path>) -> Result<&'static Pdfium> {
    PDFIUM
        .get_or_init(|| {
            let mut tried = Vec::new();
            for dir in candidates(lib_dir) {
                let path = Pdfium::pdfium_platform_library_name_at_path(&dir);
                if !path.exists() {
                    tried.push(path.display().to_string());
                    continue;
                }
                return Pdfium::bind_to_library(&path)
                    .map(Pdfium::new)
                    .map_err(|e| format!("{}: {e}", path.display()));
            }
            Err(format!(
                "PDFium introuvable (cherché : {})",
                tried.join(", ")
            ))
        })
        .as_ref()
        .map_err(|e| Error::MissingComponent(e.clone()))
}

fn load<'a>(pdfium: &'a Pdfium, input: &InputFile) -> Result<PdfDocument<'a>> {
    let password = input.password.as_ref().map(|p| p.expose());
    pdfium
        .load_pdf_from_file(&input.path, password)
        .map_err(|e| match e {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                if password.is_some() {
                    Error::WrongPassword {
                        path: input.path.clone(),
                    }
                } else {
                    Error::PasswordRequired {
                        path: input.path.clone(),
                    }
                }
            }
            other => Error::MalformedPdf {
                path: input.path.clone(),
                detail: other.to_string(),
            },
        })
}

fn page_at<'a>(doc: &PdfDocument<'a>, input: &InputFile, index: u32) -> Result<PdfPage<'a>> {
    let count = page_count_of(doc);
    let out_of_range = Error::PageOutOfRange {
        page: index.saturating_add(1),
        count,
    };
    let Ok(idx) = PdfPageIndex::try_from(index) else {
        return Err(out_of_range);
    };
    if index >= count {
        return Err(out_of_range);
    }
    doc.pages().get(idx).map_err(|e| Error::MalformedPdf {
        path: input.path.clone(),
        detail: format!("page {} illisible : {e}", index + 1),
    })
}

fn page_count_of(doc: &PdfDocument<'_>) -> u32 {
    u32::try_from(doc.pages().len()).unwrap_or(0)
}

/// Rend une page (index à partir de 0) en PNG, à la largeur demandée.
pub fn render_png(input: &InputFile, page_index: u32, width_px: u16) -> Result<Vec<u8>> {
    let pdfium = init(None)?;
    let doc = load(pdfium, input)?;
    let page = page_at(&doc, input, page_index)?;
    let config = PdfRenderConfig::new().set_target_width(i32::from(width_px));
    let image = page
        .render_with_config(&config)
        .and_then(|b| b.as_image())
        .map_err(|e| Error::Internal(e.to_string()))?;
    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| Error::Internal(e.to_string()))?;
    Ok(png)
}

/// Rend une page en RGBA brut (pour les comparaisons visuelles).
pub fn render_rgba(
    input: &InputFile,
    page_index: u32,
    width_px: u16,
) -> Result<(u32, u32, Vec<u8>)> {
    let pdfium = init(None)?;
    let doc = load(pdfium, input)?;
    let page = page_at(&doc, input, page_index)?;
    let config = PdfRenderConfig::new().set_target_width(i32::from(width_px));
    let image = page
        .render_with_config(&config)
        .and_then(|b| b.as_image())
        .map_err(|e| Error::Internal(e.to_string()))?
        .into_rgba8();
    Ok((image.width(), image.height(), image.into_raw()))
}

/// Texte de chaque page, dans l'ordre.
pub fn page_texts(input: &InputFile) -> Result<Vec<String>> {
    let pdfium = init(None)?;
    let doc = load(pdfium, input)?;
    doc.pages()
        .iter()
        .map(|p| {
            p.text()
                .map(|t| t.all())
                .map_err(|e| Error::Internal(e.to_string()))
        })
        .collect()
}

pub fn page_count(input: &InputFile) -> Result<u32> {
    let pdfium = init(None)?;
    let doc = load(pdfium, input)?;
    Ok(page_count_of(&doc))
}

/// Zone occupée par le contenu d'une page (pour le rognage automatique),
/// en fractions de la page affichée : (x, y, largeur, hauteur). `None` si
/// la page est vide.
pub fn content_box(input: &InputFile, page_index: u32) -> Result<Option<[f64; 4]>> {
    let (w, h, rgba) = render_rgba(input, page_index, 800)?;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let (r, g, b) = (rgba[i], rgba[i + 1], rgba[i + 2]);
            // Tout ce qui n'est pas (presque) blanc compte comme contenu.
            if r < 245 || g < 245 || b < 245 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 || y0 > y1 {
        return Ok(None);
    }
    // Petite respiration autour du contenu (1 % de chaque côté).
    let pad = 0.01;
    let (fw, fh) = (f64::from(w), f64::from(h));
    let left = (f64::from(x0) / fw - pad).max(0.0);
    let top = (f64::from(y0) / fh - pad).max(0.0);
    let right = ((f64::from(x1) + 1.0) / fw + pad).min(1.0);
    let bottom = ((f64::from(y1) + 1.0) / fh + pad).min(1.0);
    Ok(Some([left, top, right - left, bottom - top]))
}
