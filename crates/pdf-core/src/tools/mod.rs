//! Registre des outils. Chaque outil est exposé à l'app, à la CLI et aux
//! flux de travail par son identifiant.

use std::sync::Arc;

use crate::tool::DynTool;

pub mod rotate;
pub mod sign;

/// Tous les outils disponibles.
pub fn registry() -> Vec<Arc<dyn DynTool>> {
    vec![Arc::new(rotate::Rotate), Arc::new(sign::Sign)]
}

pub fn find(id: &str) -> Option<Arc<dyn DynTool>> {
    registry().into_iter().find(|t| t.meta().id == id)
}
