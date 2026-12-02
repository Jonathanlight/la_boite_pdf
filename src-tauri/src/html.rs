//! HTML → PDF avec le moteur web du système (WKWebView, WebView2,
//! WebKitGTK), dans une fenêtre cachée.
//!
//! - Une URL n'est chargée que sur action explicite de l'utilisateur.
//! - La fenêtre de rendu n'a aucune permission Tauri : la page chargée ne
//!   peut appeler aucune commande de l'app.
//! - macOS : WKWebView produit une seule longue page, découpée ensuite au
//!   format choisi (`pdf_core::paginate`). Windows : impression PDF de
//!   WebView2. Linux : impression vers un fichier de WebKitGTK.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use pdf_core::output::{self, OutputSettings};
use pdf_core::{Error, Produced};
use serde::{Deserialize, Serialize};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::commands::CmdError;
use crate::grants::Grants;
use crate::state::AppState;

type R<T> = Result<T, CmdError>;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HtmlSource {
    File { path: PathBuf },
    Url { url: String },
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    A4,
    Letter,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HtmlOptions {
    pub source: HtmlSource,
    pub paper: Paper,
    pub landscape: bool,
    pub margin_mm: f64,
    /// Largeur d'écran simulée, en pixels CSS.
    pub viewport_width: u32,
    /// Masquer les bandeaux cookies et de consentement.
    pub hide_banners: bool,
}

impl HtmlOptions {
    /// Largeur et hauteur de page en points (découpage macOS).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn page_points(&self) -> (f64, f64) {
        let (w, h) = match self.paper {
            Paper::A4 => (595.28, 841.89),
            Paper::Letter => (612.0, 792.0),
        };
        if self.landscape {
            (h, w)
        } else {
            (w, h)
        }
    }
}

#[derive(Serialize)]
pub struct HtmlOutput {
    path: PathBuf,
}

fn err(msg: impl Into<String>) -> CmdError {
    CmdError::from(Error::Internal(msg.into()))
}

/// Feuille de style injectée avant l'impression.
fn print_css(o: &HtmlOptions) -> String {
    let size = match o.paper {
        Paper::A4 => "A4",
        Paper::Letter => "letter",
    };
    let orient = if o.landscape { "landscape" } else { "portrait" };
    let mut css = format!("@page {{ size: {size} {orient}; margin: {}mm; }} html {{ -webkit-print-color-adjust: exact; print-color-adjust: exact; }}", o.margin_mm);
    if o.hide_banners {
        css.push_str(
            "[id*=cookie i],[class*=cookie i],[id*=consent i],[class*=consent i],[id*=gdpr i],[class*=gdpr i],\
             [aria-label*=cookie i],[id*=onetrust i],[class*=onetrust i],#didomi-host,.didomi-popup,\
             [id*=cookiebot i],.cc-window,.qc-cmp2-container{display:none!important}",
        );
    }
    css
}

fn inject_js(css: &str, hide_banners: bool) -> String {
    let css = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".into());
    let mut js = format!("(()=>{{const s=document.createElement('style');s.textContent={css};document.documentElement.appendChild(s);");
    if hide_banners {
        // Fenêtres fixées en surimpression (souvent des bandeaux) et
        // défilement rendu au document.
        js.push_str("for(const e of document.querySelectorAll('body *')){const c=getComputedStyle(e);if((c.position==='fixed'||c.position==='sticky')&&parseInt(c.zIndex||'0')>=1000)e.style.setProperty('display','none','important');}document.documentElement.style.overflow='visible';document.body&&(document.body.style.overflow='visible');");
    }
    js.push_str("})();");
    js
}

fn resolve_url(grants: &Grants, source: &HtmlSource) -> R<url::Url> {
    match source {
        HtmlSource::Url { url } => {
            let u = url::Url::parse(url.trim()).map_err(|_| {
                CmdError::from(Error::InvalidOptions("adresse web invalide".into()))
            })?;
            if u.scheme() != "https" && u.scheme() != "http" {
                return Err(CmdError::from(Error::InvalidOptions(
                    "seules les adresses http(s) sont acceptées".into(),
                )));
            }
            Ok(u)
        }
        HtmlSource::File { path } => {
            let p = grants.check(path)?;
            let ok = p
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
            if !ok {
                return Err(CmdError::from(Error::InvalidOptions(
                    "fichier HTML attendu".into(),
                )));
            }
            url::Url::from_file_path(&p).map_err(|_| err("chemin invalide"))
        }
    }
}

fn base_name(source: &HtmlSource) -> String {
    match source {
        HtmlSource::File { path } => path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "page".into()),
        HtmlSource::Url { url } => url::Url::parse(url)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_owned())
            })
            .unwrap_or_else(|| "page".into()),
    }
}

#[tauri::command]
pub async fn html_to_pdf(
    app: AppHandle,
    grants: State<'_, Arc<Grants>>,
    state: State<'_, AppState>,
    options: HtmlOptions,
    output: OutputSettings,
) -> R<HtmlOutput> {
    if !(0.0..=50.0).contains(&options.margin_mm) || !(320..=3840).contains(&options.viewport_width)
    {
        return Err(CmdError::from(Error::InvalidOptions(
            "marge (0–50 mm) ou largeur d'écran (320–3840 px) invalide".into(),
        )));
    }
    let url = resolve_url(&grants, &options.source)?;
    if let Some(dir) = &output.dir {
        grants.check(dir)?;
    }
    let scratch = state.queue()?.workspace().to_path_buf();
    let source_dir = match &options.source {
        HtmlSource::File { path } => path.parent().map(Path::to_path_buf),
        HtmlSource::Url { .. } => None,
    };

    let pdf = convert(&app, url, &options, &scratch).await?;
    let produced = Produced {
        path: pdf,
        file_name: format!("{}.pdf", base_name(&options.source)),
        warnings: vec![],
        report: None,
    };
    let dir = source_dir.unwrap_or_else(|| dirs_downloads().unwrap_or_else(|| scratch.clone()));
    let out = OutputSettings {
        dir: output.dir.clone().or(Some(dir.clone())),
        ..output
    };
    let dest = output::finalize(&produced, &out, "", &dir)?;
    grants.grant([dest.clone()]);
    Ok(HtmlOutput { path: dest })
}

/// Rend `url` en PDF dans le dossier de travail.
pub async fn convert(
    app: &AppHandle,
    url: url::Url,
    options: &HtmlOptions,
    scratch: &Path,
) -> R<PathBuf> {
    let label = format!("html-{}", uuid::Uuid::new_v4().simple());
    let (load_tx, load_rx) = mpsc::channel::<()>();
    let load_tx = parking_lot::Mutex::new(Some(load_tx));
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .visible(false)
        .inner_size(f64::from(options.viewport_width), 1200.0)
        .on_page_load(move |_, payload| {
            if payload.event() == PageLoadEvent::Finished {
                if let Some(tx) = load_tx.lock().take() {
                    let _ = tx.send(());
                }
            }
        })
        .build()
        .map_err(|e| err(e.to_string()))?;

    let result = render(&window, options, load_rx, scratch).await;
    let _ = window.destroy();
    result
}

/// Auto-test (versions de développement) : `LABOITEPDF_SELFTEST_HTML=page.html`
/// convertit la page au démarrage, écrit le chemin du PDF et quitte.
#[cfg(debug_assertions)]
pub fn selftest(app: &AppHandle) {
    let Some(src) = std::env::var_os("LABOITEPDF_SELFTEST_HTML") else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let path = PathBuf::from(src);
        let options = HtmlOptions {
            source: HtmlSource::File { path: path.clone() },
            paper: Paper::A4,
            landscape: false,
            margin_mm: 12.0,
            viewport_width: 1024,
            hide_banners: true,
        };
        let code = match url::Url::from_file_path(&path) {
            Ok(url) => match convert(&app, url, &options, &std::env::temp_dir()).await {
                Ok(pdf) => {
                    println!("SELFTEST_HTML_OK {}", pdf.display());
                    0
                }
                Err(e) => {
                    println!("SELFTEST_HTML_ERR {e:?}");
                    1
                }
            },
            Err(()) => 1,
        };
        app.exit(code);
    });
}

/// Dossier par défaut d'une page web convertie : Téléchargements.
fn dirs_downloads() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let d = PathBuf::from(home).join("Downloads");
    d.is_dir().then_some(d)
}

async fn render(
    window: &WebviewWindow,
    o: &HtmlOptions,
    load_rx: mpsc::Receiver<()>,
    scratch: &Path,
) -> R<PathBuf> {
    tauri::async_runtime::spawn_blocking(move || load_rx.recv_timeout(Duration::from_secs(45)))
        .await
        .map_err(|e| err(e.to_string()))?
        .map_err(|_| {
            CmdError::from(Error::Internal(
                "la page n'a pas fini de charger (45 s)".into(),
            ))
        })?;
    // Laisse le temps aux scripts de la page de finir leur mise en page.
    tokio_sleep(Duration::from_millis(1200)).await;
    window
        .eval(inject_js(&print_css(o), o.hide_banners))
        .map_err(|e| err(e.to_string()))?;
    tokio_sleep(Duration::from_millis(400)).await;
    let dest = scratch.join(format!("{}.pdf", uuid::Uuid::new_v4()));
    native::print(window, o, &dest).await?;
    if !dest.is_file() {
        return Err(err("le moteur web n'a produit aucun PDF"));
    }
    Ok(dest)
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

#[cfg(not(target_os = "macos"))]
async fn wait_result(rx: mpsc::Receiver<Result<(), String>>) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(120)))
        .await
        .map_err(|e| err(e.to_string()))?
        .map_err(|_| err("impression PDF : délai dépassé"))?
        .map_err(err)
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod native {
    //! WKWebView `createPDFWithConfiguration:completionHandler:`.
    use super::*;
    use block2::RcBlock;
    use objc2_foundation::{NSData, NSError};
    use objc2_web_kit::WKWebView;

    pub async fn print(window: &WebviewWindow, o: &HtmlOptions, dest: &Path) -> R<()> {
        let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
        let tx = std::sync::Mutex::new(Some(tx));
        window
            .with_webview(move |pv| {
                let tx = std::sync::Mutex::new(tx.lock().ok().and_then(|mut g| g.take()));
                let handler = RcBlock::new(move |data: *mut NSData, error: *mut NSError| {
                    // SAFETY : WebKit fournit soit des données valides, soit
                    // une erreur ; les pointeurs ne vivent que pendant l'appel.
                    let result = if data.is_null() {
                        let msg = if error.is_null() {
                            "échec".to_owned()
                        } else {
                            unsafe { (*error).localizedDescription().to_string() }
                        };
                        Err(msg)
                    } else {
                        Ok(unsafe { (*data).to_vec() })
                    };
                    if let Some(tx) = tx.lock().ok().and_then(|mut g| g.take()) {
                        let _ = tx.send(result);
                    }
                });
                // SAFETY : `inner()` est le WKWebView de la fenêtre, valide
                // sur le thread principal où ce bloc s'exécute.
                unsafe {
                    let webview: &WKWebView = &*pv.inner().cast::<WKWebView>();
                    webview.createPDFWithConfiguration_completionHandler(None, &handler);
                }
            })
            .map_err(|e| err(e.to_string()))?;
        let bytes =
            tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(120)))
                .await
                .map_err(|e| err(e.to_string()))?
                .map_err(|_| err("impression PDF : délai dépassé"))?
                .map_err(err)?;
        let mut doc =
            pdf_core::paginate::paginate_tall(&bytes, o.page_points(), o.margin_mm * 72.0 / 25.4)?;
        pdf_core::document::save(&mut doc, dest)?;
        Ok(())
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod native {
    //! WebView2 `PrintToPdf` (taille et marges via la règle CSS `@page`).
    use super::*;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2PrintSettings, ICoreWebView2_7,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows_core::{Interface, HSTRING};

    pub async fn print(window: &WebviewWindow, _o: &HtmlOptions, dest: &Path) -> R<()> {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        let tx = std::sync::Mutex::new(Some(tx));
        let path = HSTRING::from(dest.as_os_str());
        window
            .with_webview(move |pv| {
                let Some(tx) = tx.lock().ok().and_then(|mut g| g.take()) else {
                    return;
                };
                let fail = tx.clone();
                // SAFETY : appels COM sur le contrôleur de la fenêtre, depuis
                // le thread de l'interface où ce bloc s'exécute.
                let started = unsafe {
                    pv.controller()
                        .CoreWebView2()
                        .and_then(|core| core.cast::<ICoreWebView2_7>())
                        .and_then(|core| {
                            let handler =
                                PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
                                    let success = result.is_ok() && ok;
                                    let _ = tx.send(if success {
                                        Ok(())
                                    } else {
                                        Err("échec de l'impression PDF".into())
                                    });
                                    Ok(())
                                }));
                            core.PrintToPdf(&path, None::<&ICoreWebView2PrintSettings>, &handler)
                        })
                };
                if let Err(e) = started {
                    let _ = fail.send(Err(e.to_string()));
                }
            })
            .map_err(|e| err(e.to_string()))?;
        wait_result(rx).await
    }
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod native {
    //! WebKitGTK `PrintOperation` vers un fichier PDF, sans dialogue.
    use super::*;
    use webkit2gtk::PrintOperationExt;

    pub async fn print(window: &WebviewWindow, o: &HtmlOptions, dest: &Path) -> R<()> {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        let tx = std::sync::Mutex::new(Some(tx));
        let uri = url::Url::from_file_path(dest)
            .map_err(|_| err("chemin invalide"))?
            .to_string();
        let (paper, landscape, margin) = (o.paper, o.landscape, o.margin_mm);
        window
            .with_webview(move |pv| {
                let Some(tx) = tx.lock().ok().and_then(|mut g| g.take()) else {
                    return;
                };
                let op = webkit2gtk::PrintOperation::new(&pv.inner());
                let settings = gtk::PrintSettings::new();
                settings.set_printer("Print to File");
                settings.set(gtk::PRINT_SETTINGS_OUTPUT_FILE_FORMAT, Some("pdf"));
                settings.set(gtk::PRINT_SETTINGS_OUTPUT_URI, Some(&uri));
                let setup = gtk::PageSetup::new();
                setup.set_paper_size(&gtk::PaperSize::new(Some(if paper == Paper::A4 {
                    "iso_a4"
                } else {
                    "na_letter"
                })));
                setup.set_orientation(if landscape {
                    gtk::PageOrientation::Landscape
                } else {
                    gtk::PageOrientation::Portrait
                });
                for set in [
                    gtk::PageSetup::set_top_margin,
                    gtk::PageSetup::set_bottom_margin,
                    gtk::PageSetup::set_left_margin,
                    gtk::PageSetup::set_right_margin,
                ] {
                    set(&setup, margin, gtk::Unit::Mm);
                }
                op.set_print_settings(&settings);
                op.set_page_setup(&setup);
                let done = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
                let on_fail = done.clone();
                op.connect_failed(move |_, e| {
                    if let Some(tx) = on_fail.lock().ok().and_then(|mut g| g.take()) {
                        let _ = tx.send(Err(e.to_string()));
                    }
                });
                op.connect_finished(move |_| {
                    if let Some(tx) = done.lock().ok().and_then(|mut g| g.take()) {
                        let _ = tx.send(Ok(()));
                    }
                });
                op.print();
            })
            .map_err(|e| err(e.to_string()))?;
        wait_result(rx).await
    }
}
