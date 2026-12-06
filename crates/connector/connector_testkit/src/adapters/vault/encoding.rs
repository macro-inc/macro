//! The plaintext inside a `FakeVault` seal: a private, versioned binary
//! encoding of every `Credential` shape (`Credential` has no serde on purpose).
//!
//! Layout: version byte, shape tag, then the shape's fields in order. A string
//! is a big-endian `u32` length and its UTF-8 bytes; a `u64` is 8 big-endian
//! bytes; an `Option` is `0`, or `1` and the value. Nothing may follow the
//! last field.

use connector_core::model::{Credential, Secret};

/// The encoding's version; a value with any other first byte doesn't decode.
pub(super) const ENCODING_VERSION: u8 = 1;

const TOKEN: u8 = 1;
const KEY: u8 = 2;
const BASIC: u8 = 3;
const SIGNING_SECRET: u8 = 4;
const CLIENT_CREDENTIALS: u8 = 5;

const NONE: u8 = 0;
const SOME: u8 = 1;

/// `c` as bytes.
pub(super) fn encode(c: &Credential) -> Vec<u8> {
    let mut w = Writer(vec![ENCODING_VERSION]);
    match c {
        Credential::Token {
            access,
            refresh,
            expires_at,
        } => {
            w.u8(TOKEN);
            w.str(&access.0);
            w.opt(refresh.as_ref(), |w, s| w.str(&s.0));
            w.opt(expires_at.as_ref(), |w, at| w.u64(*at));
        }
        Credential::Key(key) => {
            w.u8(KEY);
            w.str(&key.0);
        }
        Credential::Basic { username, password } => {
            w.u8(BASIC);
            w.str(username);
            w.str(&password.0);
        }
        Credential::SigningSecret { key_id, secret } => {
            w.u8(SIGNING_SECRET);
            w.str(key_id);
            w.str(&secret.0);
        }
        Credential::ClientCredentials {
            client_id,
            client_secret,
            token,
        } => {
            w.u8(CLIENT_CREDENTIALS);
            w.str(client_id);
            w.str(&client_secret.0);
            w.opt(token.as_ref(), |w, (t, at)| {
                w.str(&t.0);
                w.u64(*at);
            });
        }
    }
    w.0
}

/// The credential in `bytes`, or `None` unless they are exactly one value in
/// this encoding's current version.
pub(super) fn decode(bytes: &[u8]) -> Option<Credential> {
    let mut r = Reader(bytes);
    if r.u8()? != ENCODING_VERSION {
        return None;
    }
    let credential = match r.u8()? {
        TOKEN => Credential::Token {
            access: r.secret()?,
            refresh: r.opt(Reader::secret)?,
            expires_at: r.opt(Reader::u64)?,
        },
        KEY => Credential::Key(r.secret()?),
        BASIC => Credential::Basic {
            username: r.string()?,
            password: r.secret()?,
        },
        SIGNING_SECRET => Credential::SigningSecret {
            key_id: r.string()?,
            secret: r.secret()?,
        },
        CLIENT_CREDENTIALS => Credential::ClientCredentials {
            client_id: r.string()?,
            client_secret: r.secret()?,
            token: r.opt(|r| Some((r.secret()?, r.u64()?)))?,
        },
        _ => return None,
    };
    r.0.is_empty().then_some(credential)
}

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, b: u8) {
        self.0.push(b);
    }

    fn u64(&mut self, n: u64) {
        self.0.extend_from_slice(&n.to_be_bytes());
    }

    fn str(&mut self, s: &str) {
        // A credential field over 4 GiB can't occur; saturate rather than wrap.
        let len = u32::try_from(s.len()).unwrap_or(u32::MAX);
        self.0.extend_from_slice(&len.to_be_bytes());
        self.0.extend_from_slice(s.as_bytes());
    }

    fn opt<T>(&mut self, value: Option<T>, put: impl FnOnce(&mut Self, T)) {
        match value {
            None => self.u8(NONE),
            Some(v) => {
                self.u8(SOME);
                put(self, v);
            }
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn u64(&mut self) -> Option<u64> {
        self.take(8)?.try_into().ok().map(u64::from_be_bytes)
    }

    fn string(&mut self) -> Option<String> {
        let len = u32::from_be_bytes(self.take(4)?.try_into().ok()?);
        let bytes = self.take(usize::try_from(len).ok()?)?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    fn secret(&mut self) -> Option<Secret> {
        self.string().map(Secret)
    }

    fn opt<T>(&mut self, get: impl FnOnce(&mut Self) -> Option<T>) -> Option<Option<T>> {
        match self.u8()? {
            NONE => Some(None),
            SOME => get(self).map(Some),
            _ => None,
        }
    }
}
