//! Application La Boîte PDF : relie l'interface aux crates `pdf-core` et
//! `sign-vault`. Aucune logique PDF ici.

mod commands;
mod sidecars;
mod state;

use tauri::{Manager, RunEvent};

use crate::state::AppState;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("LABOITEPDF_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = app.path();
            let cache = paths.app_cache_dir()?;
            let resources = paths.resource_dir().ok();
            if let Some(dir) = resources.as_deref() {
                // PDFium est livré dans les ressources de l'app.
                if let Err(e) = pdf_core::raster::init(Some(&dir.join("pdfium"))) {
                    tracing::warn!("{e}");
                }
            }
            let state = AppState::new(&cache, resources.as_deref())?;
            for s in &state.sidecars {
                tracing::info!(
                    id = s.id,
                    found = s.found,
                    bundled = s.bundled,
                    "composant externe"
                );
            }
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_tools,
            commands::sidecar_status,
            commands::inspect_pdf,
            commands::submit_job,
            commands::cancel_job,
            commands::pdf_size,
            commands::read_pdf_range,
            commands::reveal_in_folder,
        ])
        .build(tauri::generate_context!());

    let app = match app {
        Ok(app) => app,
        Err(e) => {
            tracing::error!("démarrage impossible : {e}");
            std::process::exit(1);
        }
    };

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = handle.try_state::<AppState>() {
                state.shutdown();
            }
        }
    });
}
