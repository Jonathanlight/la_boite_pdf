//! OCR : rend un PDF scanné indexable. Chaque page est rendue (PDFium,
//! 300 ppp), reconnue par Tesseract en mode « texte seul », et ce calque
//! de texte invisible est posé, aligné, au-dessus de la page d'origine. Le
//! contenu d'origine n'est ni rastérisé ni modifié.

use std::path::Path;
use std::time::Duration;

use lopdf::{dictionary, Document, Object, Stream};
use serde::{Deserialize, Serialize};

use super::common::{file_name, open_all, produce, stem};
use crate::content::{add_resources, append_over, free_name};
use crate::error::{Error, Result};
use crate::geometry::{page_geometry, Matrix};
use crate::raster;
use crate::sidecar::{command, wait, TESSERACT};
use crate::svg::fmt_num;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OcrOptions {
    /// Codes de langue Tesseract (`fra`, `eng`, `deu`…).
    pub languages: Vec<String>,
    /// Ne pas traiter les pages qui contiennent déjà du texte.
    pub skip_text_pages: bool,
    /// Produire aussi un fichier texte brut.
    pub export_text: bool,
    pub dpi: u32,
}

impl Default for OcrOptions {
    fn default() -> Self {
        OcrOptions {
            languages: vec!["fra".into(), "eng".into()],
            skip_text_pages: true,
            export_text: false,
            dpi: 300,
        }
    }
}

pub struct Ocr;

/// Langues installées pour Tesseract.
pub fn available_languages() -> Result<Vec<String>> {
    let exe = TESSERACT.locate()?;
    let out = command(&exe)
        .arg("--list-langs")
        .output()
        .map_err(|e| Error::io(&exe, e))?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let mut langs: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains(' ') && !l.ends_with(':') && *l != "osd")
        .map(str::to_owned)
        .collect();
    langs.sort();
    Ok(langs)
}

fn tesseract(
    image: &Path,
    base: &Path,
    o: &OcrOptions,
    cancel: &crate::progress::CancelToken,
) -> Result<()> {
    let exe = TESSERACT.locate()?;
    let mut cmd = command(&exe);
    // Données de langue embarquées à côté de l'exécutable, si présentes.
    if let Some(data) = exe
        .parent()
        .map(|d| d.join("tessdata"))
        .filter(|d| d.is_dir())
    {
        cmd.env("TESSDATA_PREFIX", data);
    }
    cmd.arg(image).arg(base).args([
        "-l",
        &o.languages.join("+"),
        "--dpi",
        &o.dpi.to_string(),
        "-c",
        "textonly_pdf=1",
        "pdf",
    ]);
    if o.export_text {
        cmd.arg("txt");
    }
    let child = cmd.spawn().map_err(|e| Error::io(&exe, e))?;
    let out = wait(child, Duration::from_secs(300), cancel, &exe)?;
    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(Error::Internal(format!("Tesseract : {msg}")));
    }
    Ok(())
}

/// Importe la page (unique) du PDF « texte seul » de Tesseract comme Form
/// XObject dans `doc`. Renvoie l'objet et sa taille (points).
fn import_text_layer(doc: &mut Document, layer: &Path) -> Result<(lopdf::ObjectId, f64, f64)> {
    let mut src = Document::load(layer).map_err(|e| Error::from_lopdf(layer, e))?;
    src.renumber_objects_with(doc.max_id + 1);
    let page = *src
        .get_pages()
        .get(&1)
        .ok_or_else(|| Error::Internal("calque OCR vide".into()))?;
    let content = src.get_page_content(page);
    let pd = src
        .get_dictionary(page)
        .map_err(|e| Error::Internal(e.to_string()))?
        .clone();
    let mb: Vec<f64> = pd
        .get(b"MediaBox")
        .and_then(Object::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|o| o.as_float().ok().map(f64::from))
                .collect()
        })
        .unwrap_or_default();
    let [x0, y0, x1, y1] = mb[..] else {
        return Err(Error::Internal("calque OCR sans MediaBox".into()));
    };
    let resources = match pd.get(b"Resources") {
        Ok(Object::Reference(id)) => src.get_dictionary(*id).cloned().unwrap_or_default(),
        Ok(Object::Dictionary(d)) => d.clone(),
        _ => lopdf::Dictionary::new(),
    };
    doc.max_id = doc.max_id.max(src.max_id);
    for (id, obj) in std::mem::take(&mut src.objects) {
        // On ne reprend que ce qui sert au contenu (polices, ToUnicode…).
        if obj
            .as_dict()
            .is_ok_and(|d| d.has_type(b"Page") || d.has_type(b"Pages") || d.has_type(b"Catalog"))
        {
            continue;
        }
        doc.objects.insert(id, obj);
    }
    let bbox: Vec<Object> = [x0, y0, x1, y1]
        .iter()
        .map(|v| Object::Real(*v as f32))
        .collect();
    let mut form = Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox, "Resources" => resources },
        content,
    );
    let _ = form.compress();
    Ok((doc.add_object(form), x1 - x0, y1 - y0))
}

impl Tool for Ocr {
    type Options = OcrOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "ocr",
            category: Category::Optimize,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_ocr",
            path_options: &[],
        }
    }

    fn validate(&self, o: &OcrOptions) -> Result<()> {
        let valid = |l: &String| {
            (3..=12).contains(&l.len()) && l.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        };
        if o.languages.is_empty() || !o.languages.iter().all(valid) {
            return Err(Error::InvalidOptions("langue OCR invalide".into()));
        }
        if !(100..=600).contains(&o.dpi) {
            return Err(Error::InvalidOptions(
                "résolution entre 100 et 600 ppp".into(),
            ));
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &OcrOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            let (mut docs, warnings) = open_all(std::slice::from_ref(input))?;
            let doc = &mut docs[0];
            let existing = raster::page_texts(input)?;
            let pages = doc.get_pages();
            let total = pages.len() as u64;
            let mut texts = Vec::new();
            let mut done = 0;
            for (n, page) in pages {
                ctx.cancel.check()?;
                let idx = (n - 1) as usize;
                // Quelques caractères suffisent : un scan n'en a aucun.
                let has_text = existing
                    .get(idx)
                    .is_some_and(|t| t.chars().filter(|c| !c.is_whitespace()).count() >= 3);
                if o.skip_text_pages && has_text {
                    texts.push(existing.get(idx).cloned().unwrap_or_default());
                    ctx.progress.report(u64::from(n), total);
                    continue;
                }
                let g = page_geometry(doc, page);
                let width_px = u16::try_from((g.width * f64::from(o.dpi) / 72.0).round() as u64)
                    .unwrap_or(u16::MAX);
                let png = raster::render_png(input, n - 1, width_px)?;
                let work = ctx.scratch.join(format!("ocr-{n}"));
                std::fs::create_dir_all(&work).map_err(|e| Error::io(&work, e))?;
                let img = work.join("page.png");
                std::fs::write(&img, png).map_err(|e| Error::io(&img, e))?;
                let base = work.join("page");
                tesseract(&img, &base, o, ctx.cancel)?;
                let (form, tw, th) = import_text_layer(doc, &base.with_extension("pdf"))?;
                // Repère du calque (origine en bas à gauche) → page affichée → page PDF.
                let m = Matrix::scale(g.width / tw, -g.height / th)
                    .then(Matrix::translate(0.0, g.height))
                    .then(g.display_to_user);
                let name = free_name(doc, page, b"XObject", "LbpOcr");
                add_resources(
                    doc,
                    page,
                    b"XObject",
                    &[(name.clone(), Object::Reference(form))],
                )?;
                let mut ops = String::from("q ");
                for v in m.0 {
                    fmt_num(&mut ops, v);
                    ops.push(' ');
                }
                ops.push_str(&format!("cm /{name} Do Q\n"));
                append_over(doc, page, ops.as_bytes())?;
                if o.export_text {
                    texts.push(
                        std::fs::read_to_string(base.with_extension("txt")).unwrap_or_default(),
                    );
                }
                let _ = std::fs::remove_dir_all(&work);
                done += 1;
                ctx.progress.report(u64::from(n), total);
            }
            let mut warnings = warnings;
            if done == 0 {
                warnings.push("already_searchable".to_owned());
            }
            out.push(produce(doc, ctx, file_name(&input.path), warnings)?);
            if o.export_text {
                let txt = ctx.scratch.join(format!("{}.txt", uuid::Uuid::new_v4()));
                std::fs::write(&txt, texts.join("\n\u{000C}\n")).map_err(|e| Error::io(&txt, e))?;
                out.push(Produced {
                    path: txt,
                    file_name: format!("{}.txt", stem(&input.path)),
                    warnings: vec![],
                    report: None,
                });
            }
        }
        Ok(out)
    }
}
