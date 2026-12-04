//! Trusts Android's CA certificates in libgit2.
//!
//! The vendored OpenSSL on Android is built with `no-stdio`, so it cannot read certificate
//! files or directories itself; the agent parses them and hands them to libgit2 in memory.

use crate::error::Result;
use foreign_types::ForeignType;
use openssl::x509::X509;
use std::ffi::c_int;
use std::path::Path;

/// libgit2's `GIT_OPT_ADD_SSL_X509_CERT`, which libgit2-sys 0.18.5 does not export.
/// Re-check it in libgit2's `git2/common.h` whenever libgit2-sys is upgraded.
const GIT_OPT_ADD_SSL_X509_CERT: c_int = 45;

/// The certificate in each PEM file of `dir`; unreadable or unparsable files are skipped.
pub fn load_dir(dir: &Path) -> Vec<X509> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            log::warn!("Cannot read CA certificates in {}: {e}", dir.display());
            return Vec::new();
        }
    };
    let mut certs = Vec::new();
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(e) => {
                log::warn!("Cannot list CA certificates in {}: {e}", dir.display());
                continue;
            }
        };
        let cert = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|pem| X509::from_pem(&pem).map_err(|e| e.to_string()));
        match cert {
            Ok(cert) => certs.push(cert),
            Err(e) => log::warn!("Skipping CA certificate {}: {e}", path.display()),
        }
    }
    certs
}

/// Add `certs` to the trust store libgit2 uses for HTTPS; returns how many were added.
pub fn register(certs: &[X509]) -> Result<usize> {
    libgit2_sys::init();
    for cert in certs {
        // SAFETY: the option takes an `X509 *`; OpenSSL keeps its own reference to the cert.
        let code =
            unsafe { libgit2_sys::git_libgit2_opts(GIT_OPT_ADD_SSL_X509_CERT, cert.as_ptr()) };
        if code < 0 {
            return Err(git2::Error::last_error(code).into());
        }
    }
    Ok(certs.len())
}

/// Trust the system CA certificates; Android 14+ keeps the updatable ones in the Conscrypt APEX.
#[cfg(target_os = "android")]
pub fn register_system() {
    let Some(dir) = [
        "/apex/com.android.conscrypt/cacerts",
        "/system/etc/security/cacerts",
    ]
    .into_iter()
    .map(Path::new)
    .find(|dir| dir.is_dir()) else {
        log::error!("Found no system CA certificates; HTTPS remotes will fail certificate checks");
        return;
    };
    match register(&load_dir(dir)) {
        Ok(count) => log::info!("Trusting {count} CA certificates from {}", dir.display()),
        Err(e) => log::error!("Cannot trust the system CA certificates: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openssl::asn1::Asn1Time;
    use openssl::ec::{EcGroup, EcKey};
    use openssl::hash::MessageDigest;
    use openssl::nid::Nid;
    use openssl::pkey::PKey;
    use openssl::x509::X509Name;

    fn self_signed() -> X509 {
        let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).expect("should load the curve");
        let key = EcKey::generate(&group).expect("should generate a key");
        let key = PKey::from_ec_key(key).expect("should wrap the key");
        let mut name = X509Name::builder().expect("should start a name");
        name.append_entry_by_text("CN", "Axis test CA")
            .expect("should set the common name");
        let name = name.build();
        let mut cert = X509::builder().expect("should start a certificate");
        cert.set_subject_name(&name)
            .expect("should set the subject");
        cert.set_issuer_name(&name).expect("should set the issuer");
        cert.set_pubkey(&key).expect("should set the key");
        let now = Asn1Time::days_from_now(0).expect("should get the time");
        cert.set_not_before(&now).expect("should set the start");
        let tomorrow = Asn1Time::days_from_now(1).expect("should get the time");
        cert.set_not_after(&tomorrow).expect("should set the end");
        cert.sign(&key, MessageDigest::sha256())
            .expect("should sign");
        cert.build()
    }

    #[test]
    fn loads_pem_files_skips_the_rest_and_registers_with_libgit2() {
        let dir = tempfile::tempdir().expect("should create temp dir");
        let cert = self_signed();
        let pem = cert.to_pem().expect("should encode the certificate");
        std::fs::write(dir.path().join("a.0"), pem).expect("should write the certificate");
        std::fs::write(dir.path().join("b.0"), "not a certificate").expect("should write junk");
        std::fs::create_dir(dir.path().join("c.0")).expect("should create a directory");

        let certs = load_dir(dir.path());
        assert_eq!(certs.len(), 1);
        assert_eq!(
            certs[0].to_der().expect("should encode"),
            cert.to_der().expect("should encode")
        );
        assert_eq!(load_dir(&dir.path().join("missing")).len(), 0);
        assert_eq!(
            register(&certs).expect("libgit2 should accept the certificate"),
            1
        );
    }
}
