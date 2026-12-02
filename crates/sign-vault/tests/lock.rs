#![allow(clippy::unwrap_used, clippy::expect_used)] // tests : un échec doit paniquer

use sign_vault::export;
use sign_vault::kdf::KdfParams;
use sign_vault::keys::{MemorySlot, StaticKey};
use sign_vault::lock::{self, LockConfig, LockMode, PasswordKey};
use sign_vault::{ItemKind, Vault, VaultError};

fn fast() -> KdfParams {
    KdfParams::fast_for_tests()
}

#[test]
fn password_lock_makes_the_key_unrecoverable_without_password() {
    let dir = tempfile::tempdir().unwrap();
    let slot = MemorySlot::default();
    let id = {
        let mut vault = Vault::open(dir.path(), &StaticKey([7; 32])).unwrap();
        let id = vault
            .add(ItemKind::Signature, "Principale", b"<svg/>")
            .unwrap()
            .id;
        slot.0.lock().unwrap().replace([7; 32]);
        lock::enable(
            dir.path(),
            vault.master_key(),
            LockMode::Password,
            "correct horse",
            5,
            fast(),
            &slot,
        )
        .unwrap();
        id
    };
    // La clé a quitté le trousseau.
    assert!(slot.0.lock().unwrap().is_none());

    let cfg = LockConfig::load(dir.path()).unwrap();
    assert_eq!(cfg.mode, LockMode::Password);
    assert_eq!(cfg.auto_lock_minutes, 5);
    // lock.json ne contient pas la clé en clair.
    let raw = std::fs::read(dir.path().join("lock.json")).unwrap();
    assert!(!raw.windows(32).any(|w| w == [7u8; 32]));

    let wrong = Vault::open(
        dir.path(),
        &PasswordKey {
            config: &cfg,
            password: "faux mot",
        },
    )
    .err();
    assert!(matches!(wrong, Some(VaultError::WrongPassword)));

    let vault = Vault::open(
        dir.path(),
        &PasswordKey {
            config: &cfg,
            password: "correct horse",
        },
    )
    .unwrap();
    assert_eq!(vault.read(id).unwrap().as_slice(), b"<svg/>");
}

#[test]
fn biometric_mode_keeps_a_password_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let slot = MemorySlot::default();
    let vault = Vault::open(dir.path(), &StaticKey([9; 32])).unwrap();
    lock::enable(
        dir.path(),
        vault.master_key(),
        LockMode::Biometric,
        "secours!",
        0,
        fast(),
        &slot,
    )
    .unwrap();
    assert_eq!(*slot.0.lock().unwrap(), Some([9; 32]));
    let cfg = LockConfig::load(dir.path()).unwrap();
    assert!(Vault::open(
        dir.path(),
        &PasswordKey {
            config: &cfg,
            password: "secours!"
        }
    )
    .is_ok());
}

#[test]
fn disabling_puts_the_key_back() {
    let dir = tempfile::tempdir().unwrap();
    let slot = MemorySlot::default();
    let vault = Vault::open(dir.path(), &StaticKey([3; 32])).unwrap();
    lock::enable(
        dir.path(),
        vault.master_key(),
        LockMode::Password,
        "motdepasse",
        0,
        fast(),
        &slot,
    )
    .unwrap();
    lock::disable(dir.path(), vault.master_key(), &slot).unwrap();
    assert_eq!(*slot.0.lock().unwrap(), Some([3; 32]));
    assert_eq!(LockConfig::load(dir.path()).unwrap().mode, LockMode::None);
}

#[test]
fn weak_passwords_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::open(dir.path(), &StaticKey([1; 32])).unwrap();
    let r = lock::enable(
        dir.path(),
        vault.master_key(),
        LockMode::Password,
        "123",
        0,
        fast(),
        &MemorySlot::default(),
    );
    assert!(matches!(r, Err(VaultError::WeakPassword)));
}

#[test]
fn export_import_roundtrip_between_machines() {
    let a = tempfile::tempdir().unwrap();
    let mut source = Vault::open(a.path(), &StaticKey([1; 32])).unwrap();
    let sig = source
        .add(ItemKind::Signature, "Signature", b"<svg id='a'/>")
        .unwrap()
        .id;
    source
        .update_meta(sig, |m| {
            m.favorite = true;
            m.attrs.insert("ink".into(), "#2440C9".into());
        })
        .unwrap();
    source
        .add(ItemKind::Initials, "JK", b"<svg id='b'/>")
        .unwrap();

    let file = export::export(&source, "export-secret", fast()).unwrap();
    assert!(!file.windows(4).any(|w| w == b"<svg"), "export en clair");

    // Autre machine : autre clé maîtresse.
    let b = tempfile::tempdir().unwrap();
    let mut target = Vault::open(b.path(), &StaticKey([2; 32])).unwrap();
    assert!(matches!(
        export::import(&mut target, &file, "mauvais"),
        Err(VaultError::WrongPassword)
    ));
    assert_eq!(
        export::import(&mut target, &file, "export-secret").unwrap(),
        2
    );
    let first = target.list()[0].clone();
    assert_eq!(first.name, "Signature");
    assert!(first.favorite);
    assert_eq!(
        first.attrs.get("ink").and_then(|v| v.as_str()),
        Some("#2440C9")
    );
    assert_eq!(target.read(first.id).unwrap().as_slice(), b"<svg id='a'/>");

    let mut truncated = file.clone();
    truncated.truncate(20);
    assert!(export::import(&mut target, &truncated, "export-secret").is_err());
}

#[test]
fn duplicate_is_placed_after_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let mut v = Vault::open(dir.path(), &StaticKey([4; 32])).unwrap();
    let a = v.add(ItemKind::Signature, "A", b"a").unwrap().id;
    let b = v.add(ItemKind::Signature, "B", b"b").unwrap().id;
    let copy = v.duplicate(a, " (copie)").unwrap();
    let names: Vec<_> = v.list().iter().map(|m| m.name.clone()).collect();
    assert_eq!(names, vec!["A", "A (copie)", "B"]);
    assert_eq!(v.read(copy.id).unwrap().as_slice(), b"a");
    assert_ne!(copy.id, a);
    let _ = b;
}
