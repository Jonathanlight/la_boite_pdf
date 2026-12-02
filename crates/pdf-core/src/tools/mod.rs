//! Registre des outils. Chaque outil est exposé à l'app, à la CLI et aux
//! flux de travail par son identifiant.

use std::sync::Arc;

use crate::tool::DynTool;

pub mod common;
pub mod compress;
pub mod crop;
pub mod merge;
pub mod organize;
pub mod page_numbers;
pub mod protect;
pub mod repair;
pub mod rotate;
pub mod sign;
pub mod split;
pub mod watermark;

/// Tous les outils disponibles.
pub fn registry() -> Vec<Arc<dyn DynTool>> {
    vec![
        Arc::new(rotate::Rotate),
        Arc::new(sign::Sign),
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
    ]
}

pub fn find(id: &str) -> Option<Arc<dyn DynTool>> {
    registry().into_iter().find(|t| t.meta().id == id)
}
