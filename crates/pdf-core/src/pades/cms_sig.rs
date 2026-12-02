//! Structure CMS SignedData détachée pour PAdES B-B : construite avec le
//! crate `cms`, plus l'attribut ESS `signing-certificate-v2` (RFC 5035),
//! obligatoire en PAdES et absent des crates stables.

use cms::builder::{SignedDataBuilder, SignerInfoBuilder};
use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::content_info::ContentInfo;
use cms::signed_data::{EncapsulatedContentInfo, SignedData, SignerIdentifier};
use der::asn1::{OctetString, SetOfVec};
use der::{Any, Decode, Encode, Sequence};
use sha2::{Digest, Sha256, Sha384, Sha512};
use spki::{AlgorithmIdentifierOwned, ObjectIdentifier};
use x509_cert::attr::{Attribute, AttributeValue};
use x509_cert::ext::pkix::name::{GeneralName, GeneralNames};
use x509_cert::serial_number::SerialNumber;
use x509_cert::Certificate;

use super::identity::{bad, Identity, SigningKey};
use crate::error::{Error, Result};

const OID_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.1");
const OID_SIGNED_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.2");
const OID_SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");
const OID_SHA384: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.2");
const OID_SHA512: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.3");
const OID_MESSAGE_DIGEST: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.4");
const OID_SIGNING_CERT_V2: ObjectIdentifier =
    ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.47");
const OID_RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const OID_EC: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const OID_P256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");
const OID_P384: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.132.0.34");

/// `IssuerSerial ::= SEQUENCE { issuer GeneralNames, serialNumber }`
#[derive(Sequence)]
struct IssuerSerial {
    issuer: GeneralNames,
    serial_number: SerialNumber,
}

/// `ESSCertIDv2` avec l'algorithme par défaut (SHA-256), donc omis en DER.
#[derive(Sequence)]
struct EssCertIdV2 {
    cert_hash: OctetString,
    issuer_serial: Option<IssuerSerial>,
}

#[derive(Sequence)]
struct SigningCertificateV2 {
    certs: Vec<EssCertIdV2>,
}

fn der_err(e: der::Error) -> Error {
    bad(e.to_string())
}

fn signing_certificate_v2(cert: &Certificate) -> Result<Attribute> {
    let cert_der = cert.to_der().map_err(der_err)?;
    let value = SigningCertificateV2 {
        certs: vec![EssCertIdV2 {
            cert_hash: OctetString::new(Sha256::digest(&cert_der).to_vec()).map_err(der_err)?,
            issuer_serial: Some(IssuerSerial {
                issuer: vec![GeneralName::DirectoryName(
                    cert.tbs_certificate.issuer.clone(),
                )],
                serial_number: cert.tbs_certificate.serial_number.clone(),
            }),
        }],
    };
    let any = AttributeValue::from_der(&value.to_der().map_err(der_err)?).map_err(der_err)?;
    let mut values = SetOfVec::new();
    values.insert(any).map_err(der_err)?;
    Ok(Attribute {
        oid: OID_SIGNING_CERT_V2,
        values,
    })
}

/// Algorithme d'empreinte adapté à la clé.
pub fn digest_for(key: &SigningKey) -> ObjectIdentifier {
    match key {
        SigningKey::P384(_) => OID_SHA384,
        _ => OID_SHA256,
    }
}

pub fn hash(oid: ObjectIdentifier, data: &[&[u8]]) -> Result<Vec<u8>> {
    macro_rules! h {
        ($d:ty) => {{
            let mut d = <$d>::new();
            for part in data {
                d.update(part);
            }
            Ok(d.finalize().to_vec())
        }};
    }
    match oid {
        OID_SHA256 => h!(Sha256),
        OID_SHA384 => h!(Sha384),
        OID_SHA512 => h!(Sha512),
        other => Err(bad(format!("empreinte non prise en charge ({other})"))),
    }
}

fn build<S, Sig>(
    signer: &S,
    identity: &Identity,
    digest_alg: ObjectIdentifier,
    digest: &[u8],
) -> Result<Vec<u8>>
where
    S: signature::Keypair + spki::DynSignatureAlgorithmIdentifier + signature::Signer<Sig>,
    Sig: spki::SignatureBitStringEncoding,
{
    let econtent = EncapsulatedContentInfo {
        econtent_type: OID_DATA,
        econtent: None,
    };
    let digest_algorithm = AlgorithmIdentifierOwned {
        oid: digest_alg,
        parameters: None,
    };
    let sid = SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
        issuer: identity.cert.tbs_certificate.issuer.clone(),
        serial_number: identity.cert.tbs_certificate.serial_number.clone(),
    });
    let mut si = SignerInfoBuilder::new(
        signer,
        sid,
        digest_algorithm.clone(),
        &econtent,
        Some(digest),
    )
    .map_err(|e| bad(e.to_string()))?;
    si.add_signed_attribute(signing_certificate_v2(&identity.cert)?)
        .map_err(|e| bad(e.to_string()))?;
    let mut sd = SignedDataBuilder::new(&econtent);
    sd.add_digest_algorithm(digest_algorithm)
        .map_err(|e| bad(e.to_string()))?;
    sd.add_certificate(CertificateChoices::Certificate(identity.cert.clone()))
        .map_err(|e| bad(e.to_string()))?;
    for c in &identity.chain {
        sd.add_certificate(CertificateChoices::Certificate(c.clone()))
            .map_err(|e| bad(e.to_string()))?;
    }
    sd.add_signer_info::<S, Sig>(si)
        .map_err(|e| bad(e.to_string()))?;
    let ci = sd.build().map_err(|e| bad(e.to_string()))?;
    ci.to_der().map_err(der_err)
}

/// Signe l'empreinte `digest` (déjà calculée sur les plages du PDF) et
/// renvoie le CMS DER à placer dans `/Contents`.
pub fn sign_digest(identity: &Identity, digest: &[u8]) -> Result<Vec<u8>> {
    let alg = digest_for(&identity.key);
    match &identity.key {
        SigningKey::Rsa(k) => {
            let signer = rsa::pkcs1v15::SigningKey::<Sha256>::new((**k).clone());
            build::<_, rsa::pkcs1v15::Signature>(&signer, identity, alg, digest)
        }
        SigningKey::P256(k) => build::<_, p256::ecdsa::DerSignature>(k, identity, alg, digest),
        SigningKey::P384(k) => build::<_, p384::ecdsa::DerSignature>(k, identity, alg, digest),
    }
}

/// Résultat de la vérification cryptographique d'un CMS.
pub struct CmsCheck {
    pub signer: Certificate,
    pub certificates: Vec<Certificate>,
    pub digest_matches: bool,
    pub signature_valid: bool,
    pub digest_algorithm: ObjectIdentifier,
}

fn verify_signature(
    spki: &spki::SubjectPublicKeyInfoOwned,
    digest_alg: ObjectIdentifier,
    message: &[u8],
    sig: &[u8],
) -> bool {
    use signature::Verifier;
    let spki_der = match spki.to_der() {
        Ok(d) => d,
        Err(_) => return false,
    };
    match spki.algorithm.oid {
        OID_RSA => {
            use rsa::pkcs8::DecodePublicKey;
            let Ok(pk) = rsa::RsaPublicKey::from_public_key_der(&spki_der) else {
                return false;
            };
            let Ok(s) = rsa::pkcs1v15::Signature::try_from(sig) else {
                return false;
            };
            match digest_alg {
                OID_SHA256 => rsa::pkcs1v15::VerifyingKey::<Sha256>::new(pk)
                    .verify(message, &s)
                    .is_ok(),
                OID_SHA384 => rsa::pkcs1v15::VerifyingKey::<Sha384>::new(pk)
                    .verify(message, &s)
                    .is_ok(),
                OID_SHA512 => rsa::pkcs1v15::VerifyingKey::<Sha512>::new(pk)
                    .verify(message, &s)
                    .is_ok(),
                _ => false,
            }
        }
        OID_EC => {
            use spki::DecodePublicKey;
            let curve = spki
                .algorithm
                .parameters
                .as_ref()
                .and_then(|p| p.decode_as::<ObjectIdentifier>().ok());
            match curve.ok_or(()) {
                Ok(OID_P256) => {
                    let (Ok(vk), Ok(s)) = (
                        p256::ecdsa::VerifyingKey::from_public_key_der(&spki_der),
                        p256::ecdsa::DerSignature::try_from(sig),
                    ) else {
                        return false;
                    };
                    vk.verify(message, &s).is_ok()
                }
                Ok(OID_P384) => {
                    let (Ok(vk), Ok(s)) = (
                        p384::ecdsa::VerifyingKey::from_public_key_der(&spki_der),
                        p384::ecdsa::DerSignature::try_from(sig),
                    ) else {
                        return false;
                    };
                    vk.verify(message, &s).is_ok()
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// Vérifie un CMS détaché contre les données signées (plages du PDF).
pub fn verify(cms_der: &[u8], signed_parts: &[&[u8]]) -> Result<CmsCheck> {
    // `/Contents` est complété par des zéros : on ne lit que la structure.
    let mut reader = der::SliceReader::new(cms_der).map_err(der_err)?;
    let ci: ContentInfo = der::Decode::decode(&mut reader).map_err(der_err)?;
    if ci.content_type != OID_SIGNED_DATA {
        return Err(bad("ce n'est pas un SignedData"));
    }
    let sd: SignedData = ci.content.decode_as().map_err(der_err)?;
    let certificates: Vec<Certificate> = sd
        .certificates
        .as_ref()
        .map(|set| {
            set.0
                .iter()
                .filter_map(|c| match c {
                    CertificateChoices::Certificate(c) => Some(c.clone()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let si = sd
        .signer_infos
        .0
        .as_slice()
        .first()
        .ok_or_else(|| bad("aucun signataire"))?;
    let signer = certificates
        .iter()
        .find(|c| match &si.sid {
            SignerIdentifier::IssuerAndSerialNumber(ias) => {
                c.tbs_certificate.issuer == ias.issuer
                    && c.tbs_certificate.serial_number == ias.serial_number
            }
            SignerIdentifier::SubjectKeyIdentifier(_) => true,
        })
        .cloned()
        .ok_or_else(|| bad("certificat du signataire absent"))?;

    let digest_algorithm = si.digest_alg.oid;
    let computed = hash(digest_algorithm, signed_parts)?;
    let attrs = si
        .signed_attrs
        .as_ref()
        .ok_or_else(|| bad("attributs signés absents"))?;
    let claimed: Option<Vec<u8>> = attrs
        .iter()
        .find(|a| a.oid == OID_MESSAGE_DIGEST)
        .and_then(|a| a.values.iter().next())
        .and_then(|v: &Any| v.decode_as::<OctetString>().ok())
        .map(|o| o.as_bytes().to_vec());
    let digest_matches = claimed.as_deref() == Some(computed.as_slice());
    // La signature porte sur l'encodage DER des attributs (étiquette SET).
    let attrs_der = attrs.to_der().map_err(der_err)?;
    let signature_valid = verify_signature(
        &signer.tbs_certificate.subject_public_key_info,
        digest_algorithm,
        &attrs_der,
        si.signature.as_bytes(),
    );
    Ok(CmsCheck {
        signer,
        certificates,
        digest_matches,
        signature_valid,
        digest_algorithm,
    })
}
