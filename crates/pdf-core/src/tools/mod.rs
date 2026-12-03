//! Registre des outils. Chaque outil est exposé à l'app, à la CLI et aux
//! flux de travail par son identifiant.

use std::sync::Arc;

use crate::tool::DynTool;

pub mod common;
#[cfg(feature = "pdfium")]
pub mod compare;
pub mod compress;
pub mod crop;
pub mod forms;
#[cfg(feature = "pdfium")]
pub mod from_pdf;
pub mod images_to_pdf;
#[cfg(feature = "pdfium")]
pub mod intelligence;
pub mod merge;
#[cfg(feature = "pdfium")]
pub mod ocr;
pub mod office;
pub mod organize;
pub mod page_numbers;
#[cfg(feature = "pdfium")]
pub mod pdf_to_images;
pub mod pdfa;
pub mod protect;
#[cfg(feature = "pdfium")]
pub mod redact;
pub mod repair;
pub mod rotate;
pub mod scan;
pub mod sign;
pub mod split;
pub mod watermark;

/// Tous les outils disponibles.
pub fn registry() -> Vec<Arc<dyn DynTool>> {
    vec![
        Arc::new(rotate::Rotate),
        Arc::new(sign::Sign),
        Arc::new(sign::Edit),
        Arc::new(merge::Merge),
        Arc::new(split::Split),
        Arc::new(organize::Organize),
        Arc::new(page_numbers::PageNumbers),
        Arc::new(crop::Crop),
        Arc::new(compress::Compress),
        Arc::new(repair::Repair),
        Arc::new(protect::Protect),
        Arc::new(protect::Unlock),
        Arc::new(watermark::Watermark),
        Arc::new(images_to_pdf::ImagesToPdf),
        Arc::new(forms::Forms),
        Arc::new(office::WORD),
        Arc::new(office::POWERPOINT),
        Arc::new(office::EXCEL),
        Arc::new(pdfa::Pdfa),
        Arc::new(scan::Scan),
        Arc::new(crate::workflow::Workflow),
        #[cfg(feature = "pdfium")]
        Arc::new(ocr::Ocr),
        #[cfg(feature = "pdfium")]
        Arc::new(redact::Redact),
        #[cfg(feature = "pdfium")]
        Arc::new(compare::Compare),
        #[cfg(feature = "pdfium")]
        Arc::new(pdf_to_images::PdfToImages),
        #[cfg(feature = "pdfium")]
        Arc::new(from_pdf::MARKDOWN),
        #[cfg(feature = "pdfium")]
        Arc::new(from_pdf::WORD),
        #[cfg(feature = "pdfium")]
        Arc::new(from_pdf::POWERPOINT),
        #[cfg(feature = "pdfium")]
        Arc::new(from_pdf::EXCEL),
        #[cfg(feature = "pdfium")]
        Arc::new(intelligence::Summarize),
        #[cfg(feature = "pdfium")]
        Arc::new(intelligence::Translate),
        #[cfg(feature = "pdfium")]
        Arc::new(intelligence::Rewrite),
    ]
}

pub fn find(id: &str) -> Option<Arc<dyn DynTool>> {
    registry().into_iter().find(|t| t.meta().id == id)
}
