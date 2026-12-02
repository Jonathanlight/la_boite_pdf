//! Stockage chiffré des éléments du coffre (signatures SVG, certificats).
//!
//! Disposition sur disque :
//! ```text
//! <dir>/index.lbpv          métadonnées de tous les éléments (chiffrées)
//! <dir>/items/<uuid>.lbpv   contenu de chaque élément (chiffré)
//! ```
//! Aucun nom, aucun aperçu, aucune métadonnée n'est écrit en clair.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::OsRng;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::crypto::{self, MasterKey};
use crate::error::{Result, VaultError};
use crate::keys::KeyProvider;

const INDEX_FILE: &str = "index.lbpv";
const INDEX_AAD: &[u8] = b"laboitepdf:index:v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Signature,
    Initials,
    Stamp,
    Certificate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemMeta {
    pub id: Uuid,
    pub kind: ItemKind,
    pub name: String,
    pub created_at: u64,
    pub last_used_at: Option<u64>,
    pub favorite: bool,
    /// Attributs propres au type (couleur d'encre, etc.), définis au J1.
    #[serde(default)]
    pub attrs: serde_json::Map<String, serde_json::Value>,
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    /// Dans l'ordre d'affichage choisi par l'utilisateur.
    items: Vec<ItemMeta>,
}

pub struct Vault {
    dir: PathBuf,
    key: MasterKey,
    index: Index,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn item_aad(id: &Uuid) -> Vec<u8> {
    format!("laboitepdf:item:v1:{id}").into_bytes()
}

impl Vault {
    /// Ouvre (ou crée) le coffre situé dans `dir`.
    pub fn open(dir: impl Into<PathBuf>, keys: &dyn KeyProvider) -> Result<Self> {
        Self::open_with_key(dir, keys.load_or_create()?)
    }

    /// Ouvre le coffre avec une clé déjà obtenue (déverrouillage biométrique).
    pub fn open_with_key(dir: impl Into<PathBuf>, key: MasterKey) -> Result<Self> {
        let dir = dir.into();
        let items_dir = dir.join("items");
        fs::create_dir_all(&items_dir).map_err(|e| VaultError::io(&items_dir, e))?;

        let index_path = dir.join(INDEX_FILE);
        let index = match fs::read(&index_path) {
            Ok(data) => {
                let plain = crypto::open(&key, &data, INDEX_AAD)?;
                serde_json::from_slice(&plain).map_err(|e| VaultError::Index(e.to_string()))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Index::default(),
            Err(e) => return Err(VaultError::io(index_path, e)),
        };
        Ok(Vault { dir, key, index })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Clé maîtresse du coffre ouvert (pour activer le verrouillage).
    pub fn master_key(&self) -> &MasterKey {
        &self.key
    }

    pub fn list(&self) -> &[ItemMeta] {
        &self.index.items
    }

    pub fn meta(&self, id: Uuid) -> Option<&ItemMeta> {
        self.index.items.iter().find(|m| m.id == id)
    }

    pub fn add(&mut self, kind: ItemKind, name: &str, content: &[u8]) -> Result<ItemMeta> {
        let id = Uuid::new_v4();
        let sealed = crypto::seal(&self.key, content, &item_aad(&id))?;
        write_atomic(&self.item_path(&id), &sealed)?;
        let meta = ItemMeta {
            id,
            kind,
            name: name.to_owned(),
            created_at: now(),
            last_used_at: None,
            favorite: false,
            attrs: Default::default(),
        };
        self.index.items.push(meta.clone());
        if let Err(e) = self.save_index() {
            self.index.items.pop();
            let _ = secure_delete(&self.item_path(&id));
            return Err(e);
        }
        Ok(meta)
    }

    /// Contenu déchiffré, effacé de la mémoire à la libération.
    pub fn read(&self, id: Uuid) -> Result<Zeroizing<Vec<u8>>> {
        self.meta(id).ok_or(VaultError::NotFound)?;
        let path = self.item_path(&id);
        let data = fs::read(&path).map_err(|e| VaultError::io(&path, e))?;
        crypto::open(&self.key, &data, &item_aad(&id))
    }

    /// Copie un élément, placée juste après l'original.
    pub fn duplicate(&mut self, id: Uuid, suffix: &str) -> Result<ItemMeta> {
        let original = self.meta(id).cloned().ok_or(VaultError::NotFound)?;
        let content = self.read(id)?;
        let mut copy = self.add(
            original.kind,
            &format!("{}{suffix}", original.name),
            &content,
        )?;
        let attrs = original.attrs.clone();
        self.update_meta(copy.id, |m| m.attrs = attrs)?;
        copy.attrs = original.attrs;
        let mut order: Vec<Uuid> = self
            .index
            .items
            .iter()
            .map(|m| m.id)
            .filter(|i| *i != copy.id)
            .collect();
        let pos = order
            .iter()
            .position(|i| *i == id)
            .map_or(order.len(), |p| p + 1);
        order.insert(pos, copy.id);
        self.reorder(&order)?;
        Ok(copy)
    }

    pub fn update_meta(&mut self, id: Uuid, f: impl FnOnce(&mut ItemMeta)) -> Result<()> {
        let item = self
            .index
            .items
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(VaultError::NotFound)?;
        f(item);
        item.id = id;
        self.save_index()
    }

    pub fn touch(&mut self, id: Uuid) -> Result<()> {
        let t = now();
        self.update_meta(id, |m| m.last_used_at = Some(t))
    }

    /// Réordonne selon `order` ; les éléments absents de la liste gardent
    /// leur ordre relatif, à la fin.
    pub fn reorder(&mut self, order: &[Uuid]) -> Result<()> {
        let rank = |id: &Uuid| order.iter().position(|o| o == id).unwrap_or(usize::MAX);
        self.index.items.sort_by_key(|m| rank(&m.id));
        self.save_index()
    }

    /// Suppression définitive : le fichier est écrasé par des octets
    /// aléatoires avant d'être retiré. Pas de corbeille.
    pub fn delete(&mut self, id: Uuid) -> Result<()> {
        let pos = self
            .index
            .items
            .iter()
            .position(|m| m.id == id)
            .ok_or(VaultError::NotFound)?;
        self.index.items.remove(pos);
        self.save_index()?;
        secure_delete(&self.item_path(&id))
    }

    fn item_path(&self, id: &Uuid) -> PathBuf {
        self.dir.join("items").join(format!("{id}.lbpv"))
    }

    fn save_index(&self) -> Result<()> {
        let plain = Zeroizing::new(
            serde_json::to_vec(&self.index).map_err(|e| VaultError::Index(e.to_string()))?,
        );
        let sealed = crypto::seal(&self.key, &plain, INDEX_AAD)?;
        write_atomic(&self.dir.join(INDEX_FILE), &sealed)
    }
}

/// Écrit dans un fichier voisin puis renomme : un plantage ne laisse jamais
/// un fichier à moitié écrit. Seules des données déjà chiffrées passent
/// par ici.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("tmp-{}", Uuid::new_v4()));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| VaultError::io(&tmp, e))?;
    f.write_all(data)
        .and_then(|_| f.sync_all())
        .map_err(|e| VaultError::io(&tmp, e))?;
    drop(f);
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        VaultError::io(path, e)
    })
}

/// Écrase le contenu puis supprime. Sur SSD et systèmes de fichiers
/// journalisés, l'écrasement n'offre pas de garantie physique ; le contenu
/// étant chiffré, la perte de la clé suffit à le rendre illisible.
fn secure_delete(path: &Path) -> Result<()> {
    let len = match fs::metadata(path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(VaultError::io(path, e)),
    };
    let mut f = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| VaultError::io(path, e))?;
    let mut buf = vec![0u8; usize::try_from(len).unwrap_or(0).min(1 << 20)];
    let mut remaining = len;
    while remaining > 0 {
        OsRng.fill_bytes(&mut buf);
        let n = usize::try_from(remaining.min(buf.len() as u64)).unwrap_or(buf.len());
        f.write_all(&buf[..n])
            .map_err(|e| VaultError::io(path, e))?;
        remaining -= n as u64;
    }
    f.sync_all().map_err(|e| VaultError::io(path, e))?;
    drop(f);
    fs::remove_file(path).map_err(|e| VaultError::io(path, e))
}
