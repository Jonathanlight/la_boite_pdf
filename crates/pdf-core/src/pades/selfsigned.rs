//! Certificat auto-signé de test, clairement marqué comme sans valeur de
//! confiance : il permet d'essayer la signature par certificat sans en
//! posséder un. La clé est chiffrée par le mot de passe choisi (PBES2,
//! PBKDF2-SHA256, AES-256-CBC).

use std::str::FromStr;
use std::time::Duration;

use der::Encode;
use pkcs8::EncodePrivateKey;
use rand_core::{OsRng, RngCore};
use spki::EncodePublicKey;
use x509_cert::builder::{Builder, CertificateBuilder, Profile};
use x509_cert::name::Name;
use x509_cert::serial_number::SerialNumber;
use x509_cert::spki::SubjectPublicKeyInfoOwned;
use x509_cert::time::Validity;

use super::identity::{bad, Container, FORMAT_PKCS8};
use crate::error::Result;

/// Mention apposée dans le sujet de chaque certificat de test.
pub const TEST_MARK: &str = "La Boite PDF - certificat de TEST sans valeur de confiance";

fn escape_rdn(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| {
            if matches!(c, ',' | '+' | '"' | '\\' | '<' | '>' | ';' | '=') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Génère une identité de test (ECDSA P-256, validité 3 ans) et la renvoie
/// sous forme de conteneur chiffré par `password`.
pub fn generate(common_name: &str, password: &str) -> Result<Vec<u8>> {
    generate_with_iterations(common_name, password, 600_000)
}

/// Variante à coût réglable (les tests utilisent peu d'itérations).
pub fn generate_with_iterations(
    common_name: &str,
    password: &str,
    iterations: u32,
) -> Result<Vec<u8>> {
    if password.chars().count() < 6 {
        return Err(bad("mot de passe trop court (6 caractères minimum)"));
    }
    let cn = escape_rdn(common_name);
    let cn = if cn.is_empty() {
        "Signataire de test".to_owned()
    } else {
        cn
    };
    let key = p256::ecdsa::SigningKey::random(&mut OsRng);
    let spki_der = key
        .verifying_key()
        .to_public_key_der()
        .map_err(|e| bad(e.to_string()))?;
    let spki =
        SubjectPublicKeyInfoOwned::try_from(spki_der.as_bytes()).map_err(|e| bad(e.to_string()))?;
    let subject =
        Name::from_str(&format!("CN={cn},O={TEST_MARK},C=FR")).map_err(|e| bad(e.to_string()))?;
    let mut serial = [0u8; 16];
    OsRng.fill_bytes(&mut serial);
    serial[0] &= 0x7F; // entier positif
                       // Profil « feuille » dont l'émetteur est le sujet : auto-signé, avec
                       // l'usage de clé signature + non-répudiation.
    let builder = CertificateBuilder::new(
        Profile::Leaf {
            issuer: subject.clone(),
            enable_key_agreement: false,
            enable_key_encipherment: false,
        },
        SerialNumber::new(&serial).map_err(|e| bad(e.to_string()))?,
        Validity::from_now(Duration::from_secs(3 * 365 * 24 * 3600))
            .map_err(|e| bad(e.to_string()))?,
        subject,
        spki,
        &key,
    )
    .map_err(|e| bad(e.to_string()))?;
    let cert = builder
        .build::<p256::ecdsa::DerSignature>()
        .map_err(|e| bad(e.to_string()))?;

    let mut salt = [0u8; 16];
    let mut iv = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut iv);
    let params =
        pkcs5::pbes2::Parameters::pbkdf2_sha256_aes256cbc(iterations.max(1000), &salt, &iv)
            .map_err(|e| bad(e.to_string()))?;
    let pk_der = key.to_pkcs8_der().map_err(|e| bad(e.to_string()))?;
    let pki = pkcs8::PrivateKeyInfo::try_from(pk_der.as_bytes()).map_err(|e| bad(e.to_string()))?;
    let encrypted = pki
        .encrypt_with_params(params, password)
        .map_err(|e| bad(e.to_string()))?;

    let container = Container {
        format: FORMAT_PKCS8.into(),
        data: encrypted.as_bytes().to_vec(),
        certs: vec![cert.to_der().map_err(|e| bad(e.to_string()))?],
    };
    serde_json::to_vec(&container).map_err(|e| bad(e.to_string()))
}
