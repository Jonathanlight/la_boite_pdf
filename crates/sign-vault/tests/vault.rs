#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use std::fs;
use std::path::Path;

use sign_vault::keys::StaticKey;
use sign_vault::{ItemKind, Vault, VaultError};

const MARKER: &str = "TEMOIN-SIGNATURE-EN-CLAIR";

fn svg() -> Vec<u8> {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0L10 10"/><desc>{MARKER}</desc></svg>"#)
        .into_bytes()
}

/// Parcourt récursivement `dir` et renvoie les fichiers contenant `needle`.
fn files_containing(dir: &Path, needle: &[u8]) -> Vec<String> {
    let mut hits = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if fs::read(&p)
                .unwrap()
                .windows(needle.len())
                .any(|w| w == needle)
            {
                hits.push(p.display().to_string());
            }
        }
    }
    hits
}

#[test]
fn nothing_is_written_in_clear() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(dir.path(), &StaticKey([1; 32])).unwrap();
    let meta = vault
        .add(ItemKind::Signature, "Nom-Temoin-Index", &svg())
        .unwrap();
    vault.touch(meta.id).unwrap();

    assert!(files_containing(dir.path(), MARKER.as_bytes()).is_empty());
    assert!(files_containing(dir.path(), b"Nom-Temoin-Index").is_empty());
    assert!(files_containing(dir.path(), b"<svg").is_empty());
}

#[test]
fn unreadable_without_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let id = {
        let mut vault = Vault::open(dir.path(), &StaticKey([1; 32])).unwrap();
        vault.add(ItemKind::Initials, "JK", &svg()).unwrap().id
    };

    let reopened = Vault::open(dir.path(), &StaticKey([1; 32])).unwrap();
    assert_eq!(reopened.list().len(), 1);
    assert_eq!(reopened.read(id).unwrap().as_slice(), svg().as_slice());

    let wrong = Vault::open(dir.path(), &StaticKey([2; 32])).err();
    assert!(matches!(wrong, Some(VaultError::Crypto)));
}

#[test]
fn swapped_item_files_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(dir.path(), &StaticKey([1; 32])).unwrap();
    let a = vault.add(ItemKind::Signature, "A", b"aaa").unwrap().id;
    let b = vault.add(ItemKind::Signature, "B", b"bbb").unwrap().id;
    let items = dir.path().join("items");
    fs::copy(
        items.join(format!("{a}.lbpv")),
        items.join(format!("{b}.lbpv")),
    )
    .unwrap();
    assert!(matches!(vault.read(b), Err(VaultError::Crypto)));
}

#[test]
fn delete_removes_the_file_and_entry() {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(dir.path(), &StaticKey([1; 32])).unwrap();
    let id = vault.add(ItemKind::Stamp, "Tampon", &svg()).unwrap().id;
    let file = dir.path().join("items").join(format!("{id}.lbpv"));
    assert!(file.exists());
    vault.delete(id).unwrap();
    assert!(!file.exists());
    assert!(vault.list().is_empty());
    assert!(matches!(vault.read(id), Err(VaultError::NotFound)));
}

#[test]
fn reorder_and_favorite_persist() {
    let dir = tempfile::tempdir().unwrap();
    let key = StaticKey([3; 32]);
    let (a, b) = {
        let mut v = Vault::open(dir.path(), &key).unwrap();
        let a = v.add(ItemKind::Signature, "A", b"a").unwrap().id;
        let b = v.add(ItemKind::Signature, "B", b"b").unwrap().id;
        v.reorder(&[b, a]).unwrap();
        v.update_meta(a, |m| m.favorite = true).unwrap();
        (a, b)
    };
    let v = Vault::open(dir.path(), &key).unwrap();
    let ids: Vec<_> = v.list().iter().map(|m| m.id).collect();
    assert_eq!(ids, vec![b, a]);
    assert!(v.meta(a).unwrap().favorite);
}
