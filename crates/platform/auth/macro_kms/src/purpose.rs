//! Names: what a secret is for, and the owner identities it is bound to.

/// What a ciphertext is for, such as `agent-api-key`: the `macro:purpose`
/// value of its encryption context.
///
/// Declare one per kind of secret, as a constant beside the code that stores
/// it, so a malformed name fails the build:
///
/// ```
/// use macro_kms::Purpose;
///
/// const AGENT_API_KEY: Purpose = Purpose::new("agent-api-key");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Purpose(&'static str);

impl Purpose {
    /// Panics unless `name` is kebab-case: in a `const`, at compile time.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        assert!(is_kebab_case(name), "a purpose is kebab-case");
        Self(name)
    }

    /// The purpose as it appears in the encryption context.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl std::fmt::Display for Purpose {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

/// An owner identity a ciphertext is bound to, such as `bot-id`, sent to KMS
/// as `macro:bot-id`. Declared as a constant, like [`Purpose`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContextKey(&'static str);

impl ContextKey {
    /// Panics unless `name` is kebab-case and is neither `purpose` nor
    /// `encryption-version`, which would overwrite the standard entries: in a
    /// `const`, at compile time.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        assert!(is_kebab_case(name), "a context key is kebab-case");
        assert!(
            !bytes_equal(name, "purpose") && !bytes_equal(name, "encryption-version"),
            "a context key is not reserved"
        );
        Self(name)
    }

    /// The key without its `macro:` prefix.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

const fn bytes_equal(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// Lowercase ASCII letters and digits in words joined by single hyphens.
const fn is_kebab_case(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut index = 0;
    let mut previous_was_hyphen = true;
    while index < bytes.len() {
        let byte = bytes[index];
        let is_hyphen = byte == b'-';
        let allowed = byte.is_ascii_lowercase() || byte.is_ascii_digit() || is_hyphen;
        if !allowed || (is_hyphen && previous_was_hyphen) {
            return false;
        }
        previous_was_hyphen = is_hyphen;
        index += 1;
    }
    !previous_was_hyphen
}
