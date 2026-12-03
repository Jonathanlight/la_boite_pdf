//! Application La Boîte PDF : relie l'interface aux crates `pdf-core` et
//! `sign-vault`. Aucune logique PDF ici.

mod certs;
mod cloud_ai;
mod commands;
mod grants;
mod html;
mod launch;
mod mobile;
mod prefs;
mod sidecars;
mod state;
mod updates;
mod vault;
mod workflows;

use std::sync::Arc;

use tauri::{DragDropEvent, Manager, RunEvent, WindowEvent};

use crate::grants::Grants;
use crate::state::AppState;
use crate::vault::VaultState;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("LABOITEPDF_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let context = tauri::generate_context!();
    // Mises à jour : seulement pour les paquets publiés avec une clé.
    let with_updater = context
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .is_some_and(|k| !k.is_empty());
    let mut builder = tauri::Builder::default();
    if with_updater {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let app = builder
        // En premier : une seconde instance transmet ses fichiers puis quitte.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let req = launch::parse(&args, Some(std::path::Path::new(&cwd)));
            launch::deliver(app, req);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = app.path();
            let cache = paths.app_cache_dir()?;
            let data = paths.app_data_dir()?;
            let resources = paths.resource_dir().ok();
            if let Some(dir) = resources.as_deref() {
                // PDFium est livré dans les ressources de l'app.
                if let Err(e) = pdf_core::raster::init(Some(&dir.join("pdfium"))) {
                    tracing::warn!("{e}");
                }
            }
            let state = AppState::new(&cache, resources.as_deref())?;
            // Composants trouvés (embarqués de préférence) : transmis au cœur.
            for s in &state.sidecars {
                let Some(path) = s.path.clone() else { continue };
                match s.id {
                    "qpdf" => pdf_core::qpdf::set_path(path),
                    "libreoffice" => pdf_core::sidecar::LIBREOFFICE.set_path(path),
                    "tesseract" => pdf_core::sidecar::TESSERACT.set_path(path),
                    _ => {}
                }
            }
            for s in &state.sidecars {
                tracing::info!(
                    id = s.id,
                    found = s.found,
                    bundled = s.bundled,
                    "composant externe"
                );
            }
            app.manage(state);
            let grants = Arc::new(Grants::new(&data));
            let prefs = prefs::PrefsState::load(&data, &grants);
            updates::check_on_startup(app.handle(), &prefs);
            app.manage(prefs);
            app.manage(grants);
            let vault = VaultState::new(&data);
            VaultState::spawn_auto_lock(Arc::clone(&vault), app.handle().clone());
            app.manage(vault);
            app.manage(workflows::WorkflowStore::new(&data));
            app.manage(Arc::new(mobile::MobileState::default()));
            app.manage(cloud_ai::CloudAi::new(&data));
            app.manage(Arc::new(launch::LaunchState::default()));
            // Fichiers passés au premier lancement (Windows, Linux).
            let args: Vec<String> = std::env::args().collect();
            let cwd = std::env::current_dir().ok();
            launch::deliver(app.handle(), launch::parse(&args, cwd.as_deref()));
            #[cfg(debug_assertions)]
            html::selftest(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Un fichier déposé dans la fenêtre devient accessible. Ce
            // gestionnaire s'exécute avant que l'interface ne puisse
            // demander à le lire.
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                if let Some(grants) = window.try_state::<Arc<Grants>>() {
                    grants.grant(paths.iter().cloned());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_tools,
            commands::sidecar_status,
            commands::pick_files,
            commands::pick_folder,
            commands::pick_save_path,
            commands::recent_files,
            commands::add_recent,
            commands::inspect_pdf,
            commands::detect_anchors,
            commands::detect_content_box,
            commands::vectorize_signature,
            commands::find_redactions,
            commands::compare_pdfs,
            commands::list_form_fields,
            commands::image_preview,
            commands::image_to_pdf,
            commands::submit_job,
            commands::cancel_job,
            commands::pdf_size,
            commands::read_pdf_range,
            commands::reveal_in_folder,
            vault::vault_status,
            vault::vault_unlock,
            vault::vault_lock,
            vault::vault_activity,
            vault::vault_list,
            vault::vault_get,
            vault::vault_add,
            vault::vault_update,
            vault::vault_touch,
            vault::vault_duplicate,
            vault::vault_delete,
            vault::vault_reorder,
            vault::vault_set_lock,
            vault::vault_export,
            vault::vault_import,
            certs::cert_import,
            certs::cert_create_test,
            certs::cert_sign,
            certs::verify_signatures,
            html::html_to_pdf,
            commands::ocr_languages,
            launch::launch_request,
            cloud_ai::ai_providers,
            cloud_ai::ai_configure,
            cloud_ai::ai_set_key,
            cloud_ai::ai_forget_key,
            cloud_ai::ai_preview,
            cloud_ai::ai_run,
            cloud_ai::ai_models,
            cloud_ai::ai_run_local,
            commands::page_blocks,
            commands::save_text,
            prefs::prefs_get,
            updates::update_check,
            updates::update_install,
            commands::llm_models,
            prefs::prefs_set,
            mobile::mobile_start,
            mobile::mobile_stop,
            commands::scan_preview,
            workflows::workflow_list,
            workflows::workflow_save,
            workflows::workflow_delete,
            workflows::workflow_export,
            workflows::workflow_import,
            workflows::workflow_watch_start,
            workflows::workflow_watch_stop,
            workflows::workflow_watching,
        ])
        .build(context);

    let app = match app {
        Ok(app) => app,
        Err(e) => {
            tracing::error!("démarrage impossible : {e}");
            std::process::exit(1);
        }
    };

    app.run(|handle, event| {
        // macOS : fichiers ouverts depuis le Finder (« Ouvrir avec », icône).
        #[cfg(target_os = "macos")]
        if let RunEvent::Opened { urls } = &event {
            let files = urls
                .iter()
                .filter_map(|u| u.to_file_path().ok())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
                .collect();
            launch::deliver(
                handle,
                launch::OpenRequest {
                    action: None,
                    files,
                },
            );
        }
        if let RunEvent::Exit = event {
            if let Some(state) = handle.try_state::<AppState>() {
                state.shutdown();
            }
            if let Some(vault) = handle.try_state::<Arc<VaultState>>() {
                vault.lock();
            }
        }
    });
}
