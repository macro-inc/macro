//! The `Vault` on `macro_kms` envelope encryption: a fresh KMS data key per
//! credential, AES-256-GCM locally, bound to (user, connection) both in the KMS
//! encryption context and in the AES-GCM associated data.

#[cfg(test)]
mod test;

use std::borrow::Cow;

use async_trait::async_trait;
use connector_core::model::{ConnectionId, Credential, Error, MacroUserId, Result, Sealed, Secret};
use connector_core::ports::outbound::Vault;
use macro_kms::{
    AeadCiphertext, CipherError, ContextKey, EncryptionContext, EnvelopeCipher, Kms, KmsCiphertext,
    KmsKeyArn, KmsKeyId, Nonce, Plaintext, Purpose, SchemeVersion, SealedEnvelope,
};
use serde::de::IntoDeserializer;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Never change these: stored credentials stop opening (see `macro_kms`'s guide).
const PURPOSE: Purpose = Purpose::new("connector-credential");
const VERSION: SchemeVersion = SchemeVersion::new(1);
/// The SHA-256 of the Macro user ID, hex: KMS writes the encryption context
/// to CloudTrail in the clear, and the user ID is an email address.
const USER: ContextKey = ContextKey::new("user-sha256");
const CONNECTION: ContextKey = ContextKey::new("connection-id");

/// The first byte of every sealed credential: the layout in [`KmsVault`].
const FORMAT: u8 = 1;
/// The version inside the sealed JSON.
const PAYLOAD_VERSION: u8 = 1;

/// [`Vault`] over KMS envelope encryption (`macro_kms::EnvelopeCipher`).
///
/// A sealed credential is `0x01 ‖ key ARN length (u16, big-endian) ‖ key ARN
/// ‖ wrapped data key length (u16) ‖ wrapped data key ‖ nonce (12) ‖
/// ciphertext ‖ tag`. The plaintext is the credential as versioned JSON
/// (`{"v":1,"credential":{"kind":"token",...}}`), held only in zeroizing
/// buffers.
///
/// A value that doesn't open (tampered, another user's or connection's, a
/// KMS refusal) is `NeedsReauth(connection)`; a KMS outage or throttle is
/// `Unavailable`, so a retry can still succeed.
pub struct KmsVault<K> {
    cipher: EnvelopeCipher<K>,
}

impl<K> KmsVault<K> {
    /// Generates data keys under `key`; opens with the key each value recorded,
    /// so values sealed before a key change still open.
    pub fn new(kms: K, key: KmsKeyId) -> Self {
        KmsVault {
            cipher: EnvelopeCipher::writer(kms, key),
        }
    }
}

/// The one place the encryption context is built. Separate context keys and
/// `macro_kms`'s length-prefixed associated data keep the binding unambiguous.
fn context(
    user: &MacroUserId,
    id: &ConnectionId,
) -> std::result::Result<EncryptionContext, macro_kms::ContextError> {
    let user_digest = format!("{:x}", Sha256::digest(user.as_ref().as_bytes()));
    EncryptionContext::new(
        PURPOSE,
        VERSION,
        &[(USER, &user_digest), (CONNECTION, &id.0)],
    )
}

#[async_trait]
impl<K: Kms> Vault for KmsVault<K> {
    async fn seal(&self, user: &MacroUserId, id: &ConnectionId, c: &Credential) -> Result<Sealed> {
        let context = context(user, id).map_err(|_| Error::Invalid("bad connection id".into()))?;
        let json = serde_json::to_vec(&Payload {
            v: PAYLOAD_VERSION,
            credential: StoredCredential::from(c),
        })
        .map_err(|_| Error::Unavailable)?;

        let envelope = self
            .cipher
            .seal(&context, &Plaintext::new(json))
            .await
            .inspect_err(|e| {
                tracing::error!(connection_id = %id.0, error = %e, "sealing a credential failed");
            })
            .map_err(|_| Error::Unavailable)?;
        encode(&envelope).map(Sealed)
    }

    async fn open(&self, user: &MacroUserId, id: &ConnectionId, s: &Sealed) -> Result<Credential> {
        let unusable = || Error::NeedsReauth(id.clone());
        let context = context(user, id).map_err(|_| unusable())?;
        let envelope = decode(&s.0).ok_or_else(|| {
            tracing::warn!(connection_id = %id.0, "a sealed credential is malformed");
            unusable()
        })?;

        let plaintext = self
            .cipher
            .open(&context, &envelope)
            .await
            .map_err(|e| open_error(id, &e))?;

        let payload: Payload = serde_json::from_slice(plaintext.expose()).map_err(|_| {
            tracing::warn!(connection_id = %id.0, "an opened credential doesn't parse");
            unusable()
        })?;
        if payload.v != PAYLOAD_VERSION {
            tracing::warn!(connection_id = %id.0, version = payload.v, "unknown credential version");
            return Err(unusable());
        }
        Ok(payload.credential.into())
    }
}

/// Only a value that can never open is `NeedsReauth` (its connection is then
/// marked and the user reconnects): a malformed envelope, an unknown version,
/// or KMS refusing the ciphertext (a wrong context included). A refusal about
/// the key or the caller (access denied, key disabled or gone, as in the
/// KMS-cut runbook or a key-policy slip) is `Unavailable`, like an outage:
/// fixing the policy brings every connection back, so nothing is marked.
fn open_error(id: &ConnectionId, e: &CipherError) -> Error {
    tracing::warn!(
        connection_id = %id.0,
        error = %e,
        retryable = e.is_retryable(),
        unopenable = e.is_unopenable(),
        "a sealed credential didn't open"
    );
    if e.is_unopenable() {
        Error::NeedsReauth(id.clone())
    } else {
        Error::Unavailable
    }
}

fn encode(envelope: &SealedEnvelope) -> Result<Vec<u8>> {
    let arn = envelope.kms_key_id.as_str().as_bytes();
    let data_key = envelope.encrypted_data_key.as_bytes();
    let arn_length = u16::try_from(arn.len()).map_err(|_| Error::Unavailable)?;
    let data_key_length = u16::try_from(data_key.len()).map_err(|_| Error::Unavailable)?;

    Ok([
        &[FORMAT][..],
        &arn_length.to_be_bytes(),
        arn,
        &data_key_length.to_be_bytes(),
        data_key,
        envelope.nonce.as_bytes(),
        envelope.ciphertext.as_bytes(),
    ]
    .concat())
}

/// `None` for anything not in [`encode`]'s layout. The ciphertext is the rest,
/// so an appended byte breaks its tag rather than being ignored.
fn decode(bytes: &[u8]) -> Option<SealedEnvelope> {
    let (&format, rest) = bytes.split_first()?;
    if format != FORMAT {
        return None;
    }
    let (arn, rest) = take_prefixed(rest)?;
    let (data_key, rest) = take_prefixed(rest)?;
    let (nonce, ciphertext) = rest.split_first_chunk::<12>()?;

    // `macro_kms` builds a `KmsCiphertext` only from KMS or storage; its serde
    // form (a byte sequence) is the storage path open to other crates.
    let data_key = KmsCiphertext::deserialize(
        IntoDeserializer::<serde::de::value::Error>::into_deserializer(data_key.to_vec()),
    )
    .ok()?;

    Some(SealedEnvelope {
        version: VERSION,
        ciphertext: AeadCiphertext::from_stored(ciphertext.to_vec()),
        encrypted_data_key: data_key,
        nonce: Nonce::from_stored(nonce).ok()?,
        kms_key_id: KmsKeyArn::new(String::from_utf8(arn.to_vec()).ok()?).ok()?,
    })
}

/// A big-endian `u16` length and that many bytes.
fn take_prefixed(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = bytes.split_first_chunk::<2>()?;
    let length = usize::from(u16::from_be_bytes(*length));
    (rest.len() >= length).then(|| rest.split_at(length))
}

/// The sealed JSON. Borrowed when sealing, so no secret is copied outside the
/// zeroizing buffer; owned when opening, then moved into the credential.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload<'a> {
    v: u8,
    credential: StoredCredential<'a>,
}

/// `model::Credential` by shape. Field names are stored: never rename one.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum StoredCredential<'a> {
    Token {
        access: Cow<'a, str>,
        refresh: Option<Cow<'a, str>>,
        expires_at: Option<u64>,
    },
    Key {
        key: Cow<'a, str>,
    },
    Basic {
        username: Cow<'a, str>,
        password: Cow<'a, str>,
    },
    SigningSecret {
        key_id: Cow<'a, str>,
        secret: Cow<'a, str>,
    },
    ClientCredentials {
        client_id: Cow<'a, str>,
        client_secret: Cow<'a, str>,
        token: Option<MintedToken<'a>>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MintedToken<'a> {
    token: Cow<'a, str>,
    expires_at: u64,
}

impl<'a> From<&'a Credential> for StoredCredential<'a> {
    fn from(c: &'a Credential) -> Self {
        let borrow = |s: &'a Secret| Cow::Borrowed(s.0.as_str());
        match c {
            Credential::Token {
                access,
                refresh,
                expires_at,
            } => StoredCredential::Token {
                access: borrow(access),
                refresh: refresh.as_ref().map(borrow),
                expires_at: *expires_at,
            },
            Credential::Key(key) => StoredCredential::Key { key: borrow(key) },
            Credential::Basic { username, password } => StoredCredential::Basic {
                username: Cow::Borrowed(username),
                password: borrow(password),
            },
            Credential::SigningSecret { key_id, secret } => StoredCredential::SigningSecret {
                key_id: Cow::Borrowed(key_id),
                secret: borrow(secret),
            },
            Credential::ClientCredentials {
                client_id,
                client_secret,
                token,
            } => StoredCredential::ClientCredentials {
                client_id: Cow::Borrowed(client_id),
                client_secret: borrow(client_secret),
                token: token.as_ref().map(|(token, expires_at)| MintedToken {
                    token: borrow(token),
                    expires_at: *expires_at,
                }),
            },
        }
    }
}

impl From<StoredCredential<'_>> for Credential {
    fn from(c: StoredCredential<'_>) -> Self {
        let secret = |s: Cow<'_, str>| Secret(s.into_owned());
        match c {
            StoredCredential::Token {
                access,
                refresh,
                expires_at,
            } => Credential::Token {
                access: secret(access),
                refresh: refresh.map(secret),
                expires_at,
            },
            StoredCredential::Key { key } => Credential::Key(secret(key)),
            StoredCredential::Basic { username, password } => Credential::Basic {
                username: username.into_owned(),
                password: secret(password),
            },
            StoredCredential::SigningSecret { key_id, secret: s } => Credential::SigningSecret {
                key_id: key_id.into_owned(),
                secret: secret(s),
            },
            StoredCredential::ClientCredentials {
                client_id,
                client_secret,
                token,
            } => Credential::ClientCredentials {
                client_id: client_id.into_owned(),
                client_secret: secret(client_secret),
                token: token.map(|t| (secret(t.token), t.expires_at)),
            },
        }
    }
}
