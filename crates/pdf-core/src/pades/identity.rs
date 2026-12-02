//! Identité de signature : clé privée et certificats, lus depuis un fichier
//! PKCS#12 (`.p12`/`.pfx`) ou depuis le conteneur de La Boîte PDF
//! (certificat de test généré par l'app).
//!
//! Chiffrements PKCS#12 pris en charge : PBES2 (AES, fichiers récents) et
//! PBE historique PKCS#12 avec 3DES ou RC2 (Windows, anciens OpenSSL).

use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, InnerIvInit, KeyIvInit};
use cms::content_info::ContentInfo;
use cms::encrypted_data::EncryptedData;
use der::asn1::OctetString;
use der::{Decode, Encode};
use hmac::{Hmac, Mac};
use pkcs12::kdf::{derive_key_utf8, Pkcs12KeyType};
use pkcs12::pbe_params::Pkcs12PbeParams;
use pkcs12::pfx::Pfx;
use pkcs12::safe_bag::SafeBag;
use pkcs8::{DecodePrivateKey, PrivateKeyInfo};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Sha256, Sha384, Sha512};
use spki::{AlgorithmIdentifierOwned, ObjectIdentifier};
use x509_cert::Certificate;
use zeroize::Zeroizing;

use crate::error::{Error, Result};

/// Clé privée de signature.
pub enum SigningKey {
    Rsa(Box<rsa::RsaPrivateKey>),
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
}

pub struct Identity {
    pub key: SigningKey,
    /// Certificat du signataire.
    pub cert: Certificate,
    /// Autres certificats du fichier (chaîne).
    pub chain: Vec<Certificate>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Identity(***)")
    }
}

const OID_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.1");
const OID_ENCRYPTED_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.6");
const OID_KEY_BAG: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.10.1.1");
const OID_SHROUDED_KEY_BAG: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.10.1.2");
const OID_CERT_BAG: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.10.1.3");
const OID_X509: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.22.1");
const OID_PBES2: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.5.13");
const OID_PBE_3DES: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.3");
const OID_PBE_RC2_128: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.5");
const OID_PBE_RC2_40: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.12.1.6");
const OID_SHA1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.14.3.2.26");
const OID_SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");
const OID_SHA384: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.2");
const OID_SHA512: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.3");
const OID_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const OID_EC: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const OID_P256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");
const OID_P384: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.132.0.34");

pub(crate) fn bad(detail: impl Into<String>) -> Error {
    Error::InvalidOptions(format!("certificat illisible : {}", detail.into()))
}

fn der_err(e: der::Error) -> Error {
    bad(e.to_string())
}

/// Vérifie le MAC du fichier : c'est ici qu'un mauvais mot de passe est
/// détecté.
fn verify_mac(pfx: &Pfx, content: &[u8], password: &str) -> Result<()> {
    let Some(mac) = &pfx.mac_data else {
        return Ok(());
    };
    let salt = mac.mac_salt.as_bytes();
    let it = mac.iterations;
    if !(1..=10_000_000).contains(&it) {
        return Err(bad("nombre d'itérations invalide"));
    }
    let expected = mac.mac.digest.as_bytes();
    let wrong = || Error::WrongPassword {
        path: "certificat".into(),
    };
    macro_rules! check {
        ($d:ty, $len:expr) => {{
            let key = Zeroizing::new(
                derive_key_utf8::<$d>(password, salt, Pkcs12KeyType::Mac, it, $len)
                    .map_err(der_err)?,
            );
            let mut m = <Hmac<$d> as Mac>::new_from_slice(&key).map_err(|_| bad("MAC"))?;
            m.update(content);
            m.verify_slice(expected).map_err(|_| wrong())
        }};
    }
    match mac.mac.algorithm.oid {
        OID_SHA1 => check!(Sha1, 20),
        OID_SHA256 => check!(Sha256, 32),
        OID_SHA384 => check!(Sha384, 48),
        OID_SHA512 => check!(Sha512, 64),
        other => Err(bad(format!(
            "algorithme de MAC non pris en charge ({other})"
        ))),
    }
}

/// Déchiffre un contenu protégé par mot de passe (PBES2 ou PBE PKCS#12).
fn decrypt(
    alg: &AlgorithmIdentifierOwned,
    ciphertext: &[u8],
    password: &str,
) -> Result<Zeroizing<Vec<u8>>> {
    let wrong = || Error::WrongPassword {
        path: "certificat".into(),
    };
    match alg.oid {
        OID_PBES2 => {
            let params = alg
                .parameters
                .as_ref()
                .ok_or_else(|| bad("paramètres PBES2 absents"))?;
            let params: pkcs5::pbes2::Parameters = params.decode_as().map_err(der_err)?;
            let scheme = pkcs5::EncryptionScheme::Pbes2(params);
            scheme
                .decrypt(password, ciphertext)
                .map(Zeroizing::new)
                .map_err(|_| wrong())
        }
        OID_PBE_3DES | OID_PBE_RC2_128 | OID_PBE_RC2_40 => {
            let params = alg
                .parameters
                .as_ref()
                .ok_or_else(|| bad("paramètres PBE absents"))?;
            let params: Pkcs12PbeParams = params.decode_as().map_err(der_err)?;
            let salt = params.salt.as_bytes();
            let it = params.iterations;
            if !(1..=10_000_000).contains(&it) {
                return Err(bad("nombre d'itérations invalide"));
            }
            let key_len = match alg.oid {
                OID_PBE_3DES => 24,
                OID_PBE_RC2_128 => 16,
                _ => 5,
            };
            let key = Zeroizing::new(
                derive_key_utf8::<Sha1>(password, salt, Pkcs12KeyType::EncryptionKey, it, key_len)
                    .map_err(der_err)?,
            );
            let iv = derive_key_utf8::<Sha1>(password, salt, Pkcs12KeyType::Iv, it, 8)
                .map_err(der_err)?;
            let plain = if alg.oid == OID_PBE_3DES {
                cbc::Decryptor::<des::TdesEde3>::new_from_slices(&key, &iv)
                    .map_err(|_| bad("clé 3DES"))?
                    .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
            } else {
                let cipher = rc2::Rc2::new_with_eff_key_len(&key, key_len * 8);
                cbc::Decryptor::<rc2::Rc2>::inner_iv_slice_init(cipher, &iv)
                    .map_err(|_| bad("clé RC2"))?
                    .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
            };
            plain.map(Zeroizing::new).map_err(|_| wrong())
        }
        other => Err(bad(format!("chiffrement non pris en charge ({other})"))),
    }
}

fn private_key(pki_der: &[u8]) -> Result<SigningKey> {
    let pki = PrivateKeyInfo::from_der(pki_der).map_err(|e| bad(e.to_string()))?;
    match pki.algorithm.oid {
        OID_RSA => rsa::RsaPrivateKey::from_pkcs8_der(pki_der)
            .map(|k| SigningKey::Rsa(Box::new(k)))
            .map_err(|e| bad(e.to_string())),
        OID_EC => {
            let curve: ObjectIdentifier = pki
                .algorithm
                .parameters_oid()
                .map_err(|e| bad(e.to_string()))?;
            match curve {
                OID_P256 => p256::ecdsa::SigningKey::from_pkcs8_der(pki_der)
                    .map(SigningKey::P256)
                    .map_err(|e| bad(e.to_string())),
                OID_P384 => p384::ecdsa::SigningKey::from_pkcs8_der(pki_der)
                    .map(SigningKey::P384)
                    .map_err(|e| bad(e.to_string())),
                other => Err(bad(format!("courbe non prise en charge ({other})"))),
            }
        }
        other => Err(bad(format!("type de clé non pris en charge ({other})"))),
    }
}

impl SigningKey {
    /// Clé publique encodée (SubjectPublicKeyInfo), pour l'associer à son
    /// certificat.
    pub fn public_key_der(&self) -> Result<Vec<u8>> {
        use spki::EncodePublicKey;
        let doc = match self {
            SigningKey::Rsa(k) => k.to_public_key().to_public_key_der(),
            SigningKey::P256(k) => k.verifying_key().to_public_key_der(),
            SigningKey::P384(k) => k.verifying_key().to_public_key_der(),
        };
        doc.map(|d| d.as_bytes().to_vec())
            .map_err(|e| bad(e.to_string()))
    }
}

/// `pkcs12` 0.1 conserve l'enveloppe `[0] EXPLICIT` autour du contenu
/// d'un sac (alors qu'il la retire à l'encodage) : on la retire ici.
fn bag_content(raw: &[u8]) -> Result<Vec<u8>> {
    let any = der::asn1::AnyRef::from_der(raw).map_err(der_err)?;
    if der::Tagged::tag(&any).is_context_specific() {
        Ok(any.value().to_vec())
    } else {
        Ok(raw.to_vec())
    }
}

fn parse_bags(
    bags: &[SafeBag],
    password: &str,
    keys: &mut Vec<SigningKey>,
    certs: &mut Vec<Certificate>,
) -> Result<()> {
    for bag in bags {
        let value = Zeroizing::new(bag_content(&bag.bag_value)?);
        match bag.bag_id {
            OID_SHROUDED_KEY_BAG => {
                // Structure générique : accepte PBES2 comme les PBE PKCS#12.
                let epki = pkcs12::pbe_params::EncryptedPrivateKeyInfo::from_der(&value)
                    .map_err(der_err)?;
                let plain = decrypt(
                    &epki.encryption_algorithm,
                    epki.encrypted_data.as_bytes(),
                    password,
                )?;
                keys.push(private_key(&plain)?);
            }
            OID_KEY_BAG => keys.push(private_key(&value)?),
            OID_CERT_BAG => {
                let cb = pkcs12::cert_type::CertBag::from_der(&value).map_err(der_err)?;
                if cb.cert_id == OID_X509 {
                    certs.push(Certificate::from_der(cb.cert_value.as_bytes()).map_err(der_err)?);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn pick(keys: Vec<SigningKey>, certs: Vec<Certificate>) -> Result<Identity> {
    let key = keys
        .into_iter()
        .next()
        .ok_or_else(|| bad("aucune clé privée"))?;
    let spki = key.public_key_der()?;
    let pos = certs
        .iter()
        .position(|c| {
            c.tbs_certificate
                .subject_public_key_info
                .to_der()
                .is_ok_and(|d| d == spki)
        })
        .ok_or_else(|| bad("aucun certificat ne correspond à la clé"))?;
    let mut chain = certs;
    let cert = chain.remove(pos);
    Ok(Identity { key, cert, chain })
}

/// Lit un fichier PKCS#12. Un mauvais mot de passe donne `WrongPassword`.
pub fn load_pkcs12(data: &[u8], password: &str) -> Result<Identity> {
    let pfx = Pfx::from_der(data).map_err(der_err)?;
    if pfx.auth_safe.content_type != OID_DATA {
        return Err(bad("PKCS#12 signé par clé publique non pris en charge"));
    }
    let auth_safe = pfx
        .auth_safe
        .content
        .decode_as::<OctetString>()
        .map_err(der_err)?;
    verify_mac(&pfx, auth_safe.as_bytes(), password)?;
    let contents = Vec::<ContentInfo>::from_der(auth_safe.as_bytes()).map_err(der_err)?;

    let mut keys = Vec::new();
    let mut certs = Vec::new();
    for ci in contents {
        let bags_der: Zeroizing<Vec<u8>> = match ci.content_type {
            OID_DATA => Zeroizing::new(
                ci.content
                    .decode_as::<OctetString>()
                    .map_err(der_err)?
                    .as_bytes()
                    .to_vec(),
            ),
            OID_ENCRYPTED_DATA => {
                let ed: EncryptedData = ci.content.decode_as().map_err(der_err)?;
                let enc = ed.enc_content_info;
                let ct = enc
                    .encrypted_content
                    .ok_or_else(|| bad("contenu chiffré absent"))?;
                decrypt(&enc.content_enc_alg, ct.as_bytes(), password)?
            }
            _ => continue,
        };
        let bags = Vec::<SafeBag>::from_der(&bags_der).map_err(der_err)?;
        parse_bags(&bags, password, &mut keys, &mut certs)?;
    }
    pick(keys, certs)
}

/// Conteneur de La Boîte PDF pour les identités générées : clé PKCS#8
/// chiffrée par mot de passe (PBES2) et certificats DER.
#[derive(Serialize, Deserialize)]
pub struct Container {
    pub format: String,
    /// PKCS#12 d'origine (identité importée) ou PKCS#8 chiffré (générée).
    pub data: Vec<u8>,
    #[serde(default)]
    pub certs: Vec<Vec<u8>>,
}

pub const FORMAT_PKCS12: &str = "pkcs12";
pub const FORMAT_PKCS8: &str = "pkcs8-encrypted";

/// Ouvre une identité stockée dans le coffre, avec son mot de passe.
pub fn open_container(bytes: &[u8], password: &str) -> Result<Identity> {
    let c: Container = serde_json::from_slice(bytes).map_err(|e| bad(e.to_string()))?;
    match c.format.as_str() {
        FORMAT_PKCS12 => load_pkcs12(&c.data, password),
        FORMAT_PKCS8 => {
            let epki = pkcs8::EncryptedPrivateKeyInfo::from_der(&c.data)
                .map_err(|e| bad(e.to_string()))?;
            let plain = epki.decrypt(password).map_err(|_| Error::WrongPassword {
                path: "certificat".into(),
            })?;
            let key = private_key(plain.as_bytes())?;
            let certs = c
                .certs
                .iter()
                .map(|d| Certificate::from_der(d).map_err(der_err))
                .collect::<Result<Vec<_>>>()?;
            pick(vec![key], certs)
        }
        other => Err(bad(format!("format inconnu ({other})"))),
    }
}
