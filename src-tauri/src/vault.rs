//! Bibliothèque de signatures : état du coffre (ouvert ou verrouillé),
//! verrouillage automatique après inactivité, déverrouillage par mot de
//! passe ou par Touch ID / Windows Hello.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sign_vault::kdf::KdfParams;
use sign_vault::keys::SystemKeyring;
use sign_vault::lock::{self, LockConfig, LockMode, PasswordKey};
use sign_vault::{export, ItemKind, ItemMeta, Vault, VaultError};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::commands::CmdError;
use crate::grants::Grants;

pub const SERVICE: &str = "com.jonathanlight.laboitepdf";
pub const LOCKED_EVENT: &str = "vault-locked";

pub struct VaultState {
    dir: PathBuf,
    vault: Mutex<Option<Vault>>,
    last_activity: Mutex<Instant>,
}

impl From<VaultError> for CmdError {
    fn from(e: VaultError) -> Self {
        CmdError::new(e.code(), e.to_string())
    }
}

type R<T> = Result<T, CmdError>;

impl VaultState {
    pub fn new(data_dir: &Path) -> Arc<Self> {
        Arc::new(VaultState {
            dir: data_dir.join("vault"),
            vault: Mutex::new(None),
            last_activity: Mutex::new(Instant::now()),
        })
    }

    fn config(&self) -> Result<LockConfig, VaultError> {
        LockConfig::load(&self.dir)
    }

    pub(crate) fn with<T>(&self, f: impl FnOnce(&mut Vault) -> Result<T, VaultError>) -> R<T> {
        *self.last_activity.lock() = Instant::now();
        let mut guard = self.vault.lock();
        let vault = guard.as_mut().ok_or(VaultError::Locked)?;
        Ok(f(vault)?)
    }

    /// Sans verrouillage configuré, le coffre s'ouvre tout seul.
    fn open_unlocked(&self) -> Result<(), VaultError> {
        if self.vault.lock().is_some() {
            return Ok(());
        }
        if self.config()?.mode == LockMode::None {
            let vault = Vault::open(&self.dir, &SystemKeyring::new(SERVICE))?;
            *self.vault.lock() = Some(vault);
        }
        Ok(())
    }

    pub fn lock(&self) {
        // Libérer le coffre efface la clé maîtresse de la mémoire.
        self.vault.lock().take();
    }

    /// Fil de surveillance : verrouille après la durée d'inactivité choisie.
    pub fn spawn_auto_lock(state: Arc<Self>, app: AppHandle) {
        std::thread::Builder::new()
            .name("laboitepdf-auto-lock".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(15));
                let Ok(cfg) = state.config() else { continue };
                if cfg.mode == LockMode::None || cfg.auto_lock_minutes == 0 {
                    continue;
                }
                let idle = state.last_activity.lock().elapsed();
                if idle >= Duration::from_secs(u64::from(cfg.auto_lock_minutes) * 60)
                    && state.vault.lock().is_some()
                {
                    state.lock();
                    let _ = app.emit(LOCKED_EVENT, ());
                }
            })
            .ok();
    }
}

#[derive(Serialize)]
pub struct VaultStatus {
    mode: LockMode,
    locked: bool,
    auto_lock_minutes: u32,
    biometric_available: bool,
}

fn biometric_supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

#[tauri::command]
pub fn vault_status(state: State<'_, Arc<VaultState>>) -> R<VaultStatus> {
    state.open_unlocked()?;
    let cfg = state.config()?;
    Ok(VaultStatus {
        mode: cfg.mode,
        locked: state.vault.lock().is_none(),
        auto_lock_minutes: cfg.auto_lock_minutes,
        biometric_available: biometric_supported(),
    })
}

fn authenticate_biometric(reason: &str) -> Result<(), VaultError> {
    use robius_authentication::{
        AndroidText, BiometricStrength, Context, PolicyBuilder, Text, WindowsText,
    };

    let policy = PolicyBuilder::new()
        .biometrics(Some(BiometricStrength::Strong))
        .password(true)
        .build()
        .ok_or_else(|| VaultError::AuthenticationFailed("politique refusée".into()))?;
    let text = Text {
        android: AndroidText {
            title: "La Boîte PDF",
            subtitle: None,
            description: None,
        },
        apple: reason,
        windows: WindowsText::new_truncated("La Boîte PDF", reason),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    Context::new(())
        .authenticate(text, &policy, move |r| {
            if let Ok(tx) = tx.lock() {
                let _ = tx.send(r.is_ok());
            }
        })
        .map_err(|e| VaultError::AuthenticationFailed(format!("{e:?}")))?;
    match rx.recv_timeout(Duration::from_secs(120)) {
        Ok(true) => Ok(()),
        _ => Err(VaultError::AuthenticationFailed("refusée".into())),
    }
}

/// Déverrouille : mot de passe s'il est fourni, sinon biométrie.
#[tauri::command]
pub async fn vault_unlock(state: State<'_, Arc<VaultState>>, password: Option<String>) -> R<()> {
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || -> R<()> {
        let cfg = state.config()?;
        let vault = match (cfg.mode, password) {
            (LockMode::None, _) => Vault::open(&state.dir, &SystemKeyring::new(SERVICE))?,
            (_, Some(pw)) => {
                let pw = zeroize::Zeroizing::new(pw);
                Vault::open(
                    &state.dir,
                    &PasswordKey {
                        config: &cfg,
                        password: &pw,
                    },
                )?
            }
            (LockMode::Biometric, None) => {
                authenticate_biometric("déverrouiller votre bibliothèque de signatures")?;
                let key = SystemKeyring::new(SERVICE)
                    .load_existing()?
                    .ok_or(VaultError::Locked)?;
                Vault::open_with_key(&state.dir, key)?
            }
            (LockMode::Password, None) => return Err(VaultError::WrongPassword.into()),
        };
        *state.vault.lock() = Some(vault);
        *state.last_activity.lock() = Instant::now();
        Ok(())
    })
    .await
    .map_err(|e| CmdError::new("internal", e.to_string()))?
}

#[tauri::command]
pub fn vault_lock(state: State<'_, Arc<VaultState>>) {
    state.lock();
}

#[tauri::command]
pub fn vault_activity(state: State<'_, Arc<VaultState>>) {
    *state.last_activity.lock() = Instant::now();
}

#[tauri::command]
pub fn vault_list(state: State<'_, Arc<VaultState>>) -> R<Vec<ItemMeta>> {
    state.open_unlocked()?;
    state.with(|v| Ok(v.list().to_vec()))
}

/// Contenu SVG d'un élément. Il ne transite qu'en mémoire, jusqu'à la
/// webview.
#[tauri::command]
pub fn vault_get(state: State<'_, Arc<VaultState>>, id: Uuid) -> R<String> {
    state.with(|v| {
        // Les certificats (clé privée chiffrée) ne quittent jamais Rust.
        if v.meta(id).map(|m| m.kind) == Some(ItemKind::Certificate) {
            return Err(VaultError::NotFound);
        }
        let bytes = v.read(id)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| VaultError::Corrupted)
    })
}

#[derive(Deserialize)]
pub struct NewItem {
    kind: ItemKind,
    name: String,
    svg: String,
    #[serde(default)]
    attrs: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    favorite: bool,
}

fn check_svg(svg: &str) -> R<()> {
    pdf_core::svg::parse(svg)
        .map(|_| ())
        .map_err(CmdError::from)
}

#[tauri::command]
pub fn vault_add(state: State<'_, Arc<VaultState>>, item: NewItem) -> R<ItemMeta> {
    check_svg(&item.svg)?;
    let name = item.name.trim().chars().take(80).collect::<String>();
    state.with(|v| {
        let meta = v.add(item.kind, &name, item.svg.as_bytes())?;
        let (attrs, favorite) = (item.attrs, item.favorite);
        v.update_meta(meta.id, |m| {
            m.attrs = attrs;
            m.favorite = favorite;
        })?;
        v.meta(meta.id).cloned().ok_or(VaultError::NotFound)
    })
}

#[derive(Deserialize)]
pub struct ItemPatch {
    name: Option<String>,
    favorite: Option<bool>,
    kind: Option<ItemKind>,
    attrs: Option<serde_json::Map<String, serde_json::Value>>,
}

#[tauri::command]
pub fn vault_update(state: State<'_, Arc<VaultState>>, id: Uuid, patch: ItemPatch) -> R<ItemMeta> {
    state.with(|v| {
        v.update_meta(id, |m| {
            if let Some(n) = patch.name {
                m.name = n.trim().chars().take(80).collect();
            }
            if let Some(f) = patch.favorite {
                m.favorite = f;
            }
            if let Some(k) = patch.kind {
                m.kind = k;
            }
            if let Some(a) = patch.attrs {
                m.attrs = a;
            }
        })?;
        v.meta(id).cloned().ok_or(VaultError::NotFound)
    })
}

#[tauri::command]
pub fn vault_touch(state: State<'_, Arc<VaultState>>, id: Uuid) -> R<()> {
    state.with(|v| v.touch(id))
}

#[tauri::command]
pub fn vault_duplicate(state: State<'_, Arc<VaultState>>, id: Uuid, suffix: String) -> R<ItemMeta> {
    state.with(|v| v.duplicate(id, &suffix))
}

#[tauri::command]
pub fn vault_delete(state: State<'_, Arc<VaultState>>, id: Uuid) -> R<()> {
    state.with(|v| v.delete(id))
}

#[tauri::command]
pub fn vault_reorder(state: State<'_, Arc<VaultState>>, order: Vec<Uuid>) -> R<()> {
    state.with(|v| v.reorder(&order))
}

#[tauri::command]
pub async fn vault_set_lock(
    state: State<'_, Arc<VaultState>>,
    mode: LockMode,
    password: Option<String>,
    auto_lock_minutes: u32,
) -> R<()> {
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || -> R<()> {
        let password = zeroize::Zeroizing::new(password.unwrap_or_default());
        let keyring = SystemKeyring::new(SERVICE);
        let current = state.config()?.mode;
        state.with(|v| {
            if mode == current && mode != LockMode::None && password.is_empty() {
                // Seul le délai change.
                return lock::set_auto_lock(&state.dir, auto_lock_minutes);
            }
            lock::enable(
                &state.dir,
                v.master_key(),
                mode,
                &password,
                auto_lock_minutes,
                KdfParams::default(),
                &keyring,
            )
        })
    })
    .await
    .map_err(|e| CmdError::new("internal", e.to_string()))?
}

#[tauri::command]
pub async fn vault_export(
    state: State<'_, Arc<VaultState>>,
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
    password: String,
) -> R<()> {
    let state = Arc::clone(&state);
    let grants = Arc::clone(&grants);
    tauri::async_runtime::spawn_blocking(move || -> R<()> {
        let password = zeroize::Zeroizing::new(password);
        let parent = path
            .parent()
            .ok_or_else(|| CmdError::new("io", "dossier invalide".into()))?;
        grants.check(parent)?;
        let bytes = state.with(|v| export::export(v, &password, KdfParams::default()))?;
        std::fs::write(&path, bytes).map_err(|e| CmdError::from(pdf_core::Error::io(&path, e)))
    })
    .await
    .map_err(|e| CmdError::new("internal", e.to_string()))?
}

#[tauri::command]
pub async fn vault_import(
    state: State<'_, Arc<VaultState>>,
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
    password: String,
) -> R<usize> {
    let state = Arc::clone(&state);
    let grants = Arc::clone(&grants);
    tauri::async_runtime::spawn_blocking(move || -> R<usize> {
        let password = zeroize::Zeroizing::new(password);
        let path = grants.check(&path)?;
        let data =
            std::fs::read(&path).map_err(|e| CmdError::from(pdf_core::Error::io(&path, e)))?;
        state.with(|v| export::import(v, &data, &password))
    })
    .await
    .map_err(|e| CmdError::new("internal", e.to_string()))?
}
