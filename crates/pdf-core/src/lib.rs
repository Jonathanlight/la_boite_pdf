//! Cœur PDF de La Boîte PDF : chaque outil est implémenté ici, sans
//! dépendance à Tauri, et partagé par l'app et la CLI `laboitepdf`.

pub mod assemble;
pub mod content;
pub mod document;
pub mod error;
pub mod forms;
pub mod geometry;
pub mod jobs;
pub mod llm;
pub mod metrics;
pub mod output;
#[cfg(feature = "pades")]
pub mod pades;
pub mod pages;
pub mod paginate;
pub mod pdfa;
pub mod progress;
pub mod qpdf;
pub mod scan;
pub mod secret;
pub mod sidecar;
pub mod svg;
pub mod tool;
pub mod tools;
#[cfg(feature = "vectorize")]
pub mod vectorize;
pub mod workflow;
pub mod workspace;

#[cfg(feature = "pdfium")]
pub mod anchors;
#[cfg(feature = "pdfium")]
pub mod layout;
#[cfg(feature = "pdfium")]
pub mod markdown;
#[cfg(feature = "pdfium")]
pub mod raster;
#[cfg(feature = "pdfium")]
pub mod textlayer;

pub use error::{Error, Result};
pub use tool::{InputFile, Produced, RunContext, Tool, ToolMeta};
