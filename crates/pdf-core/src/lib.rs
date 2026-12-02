//! Cœur PDF de La Boîte PDF : chaque outil est implémenté ici, sans
//! dépendance à Tauri, et partagé par l'app et la CLI `laboitepdf`.

pub mod document;
pub mod error;
pub mod jobs;
pub mod output;
pub mod pages;
pub mod progress;
pub mod secret;
pub mod tool;
pub mod tools;
pub mod workspace;

#[cfg(feature = "pdfium")]
pub mod raster;

pub use error::{Error, Result};
pub use tool::{InputFile, Produced, RunContext, Tool, ToolMeta};
