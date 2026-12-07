//! AWS Signature Version 4, for `AuthDef::Sigv4`.
//!
//! The credential is a `SigningSecret` (access key ID and secret); the region
//! comes from the connection's config (`region`, typed on the connect form).

use std::sync::Arc;

use bytes::Bytes;
use hmac::{Hmac, Mac};
use http::header::{AUTHORIZATION, HeaderValue};
use sha2::{Digest, Sha256};

use super::civil;
use super::template::ValueKind;
use crate::model::{ConnectionConfig, Credential, Error, Result};
use crate::ports::outbound::Clock;
use crate::provider::Signer;

/// Config key holding the AWS region.
pub(crate) const REGION: &str = "region";
/// S3 signs the payload hash as a header and the path as sent.
const S3: &str = "s3";

pub(crate) struct Sigv4Signer {
    pub(crate) service: String,
    pub(crate) clock: Arc<dyn Clock>,
}

impl Signer for Sigv4Signer {
    fn sign(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()> {
        let Credential::SigningSecret { key_id, secret } = c else {
            return Err(Error::Unavailable);
        };
        let region = super::value(&config.0, REGION)?;
        ValueKind::Label.checked(REGION, region)?;
        let (y, mo, d, h, mi, s) = civil(self.clock.now());
        let date = format!("{y:04}{mo:02}{d:02}");
        let amz_date = format!("{date}T{h:02}{mi:02}{s:02}Z");
        let payload = hex(&Sha256::digest(req.body()));
        let hv = |v: &str| HeaderValue::from_str(v).map_err(|_| Error::Unavailable);
        req.headers_mut().insert("x-amz-date", hv(&amz_date)?);
        if self.service == S3 {
            req.headers_mut()
                .insert("x-amz-content-sha256", hv(&payload)?);
        }

        // Canonical request.
        let uri = req.uri().clone();
        let host = uri
            .authority()
            .map(|a| a.as_str().to_owned())
            .ok_or(Error::Unavailable)?;
        let mut headers: Vec<(String, String)> = vec![("host".into(), host)];
        for (k, v) in req.headers() {
            let k = k.as_str();
            if k == "content-type" || k.starts_with("x-amz-") {
                let v = v.to_str().map_err(|_| Error::Unavailable)?;
                headers.push((
                    k.to_owned(),
                    v.split_whitespace().collect::<Vec<_>>().join(" "),
                ));
            }
        }
        headers.sort();
        let signed = headers
            .iter()
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>()
            .join(";");
        let canonical_headers: String = headers.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
        let path = self.canonical_path(uri.path());
        let mut query: Vec<(String, String)> =
            url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
                .map(|(k, v)| (encode(&k, true), encode(&v, true)))
                .collect();
        query.sort();
        let query = query
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let canonical = format!(
            "{}\n{path}\n{query}\n{canonical_headers}\n{signed}\n{payload}",
            req.method()
        );

        // String to sign, signing key, signature.
        let scope = format!("{date}/{region}/{}/aws4_request", self.service);
        let to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            hex(&Sha256::digest(canonical))
        );
        let mut key = hmac(format!("AWS4{}", secret.0).as_bytes(), date.as_bytes())?;
        for part in [region, &self.service, "aws4_request"] {
            key = hmac(&key, part.as_bytes())?;
        }
        let signature = hex(&hmac(&key, to_sign.as_bytes())?);
        let mut auth = HeaderValue::from_str(&format!(
            "AWS4-HMAC-SHA256 Credential={key_id}/{scope}, SignedHeaders={signed}, Signature={signature}"
        ))
        .map_err(|_| Error::Unavailable)?;
        auth.set_sensitive(true);
        req.headers_mut().insert(AUTHORIZATION, auth);
        Ok(())
    }
}

impl Sigv4Signer {
    /// The path as the canonical request writes it: S3 signs the path as
    /// sent; every other service encodes it once more.
    pub(crate) fn canonical_path(&self, path: &str) -> String {
        if self.service == S3 {
            path.to_owned()
        } else {
            encode(path, false)
        }
    }
}

pub(crate) fn hmac(key: &[u8], msg: &[u8]) -> Result<Vec<u8>> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).map_err(|_| Error::Unavailable)?;
    m.update(msg);
    Ok(m.finalize().into_bytes().to_vec())
}

pub(crate) fn hex(b: &[u8]) -> String {
    hex::encode(b)
}

/// AWS URI encoding: everything but unreserved characters, and `/` too
/// unless it separates path segments.
pub(crate) fn encode(s: &str, slash: bool) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) || (b == b'/' && !slash) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
