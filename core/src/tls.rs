//! Encryption for FTPS. A certificate that no authority vouches for is not accepted in
//! silence: the user sees its fingerprint once, and it is remembered for that server.

use std::sync::{Arc, Mutex};

use rustls::client::Resumption;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    CryptoProvider, WebPkiSupportedAlgorithms, aws_lc_rs, verify_tls12_signature, verify_tls13_signature,
};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::version::{TLS12, TLS13};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::error::{Error, Result};

#[cfg(not(target_os = "android"))]
type Authorities = rustls_platform_verifier::Verifier;

#[cfg(not(target_os = "android"))]
fn authorities(provider: &Arc<CryptoProvider>) -> Option<Authorities> {
    Authorities::new(provider.clone()).ok()
}

/// Android only gives its list to Java, so the list of Mozilla is used there.
#[cfg(target_os = "android")]
type Authorities = Arc<rustls::client::WebPkiServerVerifier>;

#[cfg(target_os = "android")]
fn authorities(provider: &Arc<CryptoProvider>) -> Option<Authorities> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    rustls::client::WebPkiServerVerifier::builder_with_provider(roots.into(), provider.clone()).build().ok()
}

#[derive(Debug)]
struct Verifier {
    /// Missing on a system without any authority: every certificate is then a question.
    system: Option<Authorities>,
    algorithms: WebPkiSupportedAlgorithms,
    trusted: Option<String>,
    seen: Mutex<Value>,
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let print = fingerprint(cert);
        if self.trusted.as_deref() == Some(print.as_str()) {
            return Ok(ServerCertVerified::assertion());
        }
        let checked = match &self.system {
            Some(system) => system.verify_server_cert(cert, chain, name, ocsp, now),
            None => Err(rustls::Error::General("no authority on this system".into())),
        };
        checked.inspect_err(|error| {
            *self.seen.lock().unwrap() = describe(cert, &print, &error.to_string());
        })
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

fn fingerprint(der: &[u8]) -> String {
    Sha256::digest(der).iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(":")
}

fn describe(der: &[u8], print: &str, reason: &str) -> Value {
    let mut out = json!({ "fingerprint": print, "reason": reason });
    if let Ok((_, cert)) = x509_parser::parse_x509_certificate(der) {
        out["subject"] = cert.subject().to_string().into();
        out["issuer"] = cert.issuer().to_string().into();
        out["until"] = cert.validity().not_after.timestamp().into();
        out["selfSigned"] = (cert.subject() == cert.issuer()).into();
    }
    out
}

/// One per server. Every data connection resumes the session of the control connection,
/// which many servers require.
#[derive(Clone)]
pub struct Tls {
    connector: TlsConnector,
    verifier: Arc<Verifier>,
    name: ServerName<'static>,
}

impl Tls {
    /// TLS 1.2 comes first on purpose: its sessions can be resumed as often as needed, while
    /// TLS 1.3 tickets are used once and run out after a few uploads.
    pub fn new(host: &str, trusted: Option<String>, only_13: bool) -> Result<Self> {
        let provider = Arc::new(aws_lc_rs::default_provider());
        let bad = |error: rustls::Error| Error::new("tls", error.to_string());
        let system = authorities(&provider);
        let algorithms = provider.signature_verification_algorithms;
        let verifier = Arc::new(Verifier { system, algorithms, trusted, seen: Mutex::new(Value::Null) });
        let versions: &[_] = if only_13 { &[&TLS13] } else { &[&TLS12] };
        let mut config = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(versions)
            .map_err(bad)?
            .dangerous()
            .with_custom_certificate_verifier(verifier.clone())
            .with_no_client_auth();
        config.resumption = Resumption::in_memory_sessions(64);
        let name = ServerName::try_from(host.to_owned()).map_err(|_| Error::new("bad_host", host))?;
        Ok(Self { connector: TlsConnector::from(Arc::new(config)), verifier, name })
    }

    pub async fn wrap(&self, tcp: TcpStream) -> Result<TlsStream<TcpStream>> {
        self.connector.connect(self.name.clone(), tcp).await.map_err(|error| {
            let seen = std::mem::take(&mut *self.verifier.seen.lock().unwrap());
            if seen.is_null() {
                let mut error = Error::from(error);
                if error.code != "timeout" {
                    error.code = "tls";
                }
                error
            } else {
                let code = if self.verifier.trusted.is_some() { "cert_changed" } else { "cert_unknown" };
                Error::new(code, error.to_string()).with(seen)
            }
        })
    }
}
