//! The machine's name, as forwarded telemetry and run events carry it.

/// The longest name `host.name` gets: one DNS label.
const MAX_MACHINE_NAME: usize = 63;

/// A machine's name as sent in `host.name`: 1 to 63 ASCII letters, digits, `-`
/// or `_`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineName(String);

impl MachineName {
    /// `value`, when it is a plain name.
    pub fn parse(value: &str) -> Option<Self> {
        let plain = !value.is_empty()
            && value.len() <= MAX_MACHINE_NAME
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        plain.then(|| Self(value.to_owned()))
    }

    /// This machine's hostname up to its first dot: `solaris` for
    /// `solaris.example.internal`.
    pub fn of_this_host() -> Option<Self> {
        Self::parse(host_name()?.split('.').next()?)
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// This machine's full hostname.
pub fn host_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: gethostname writes at most `len` bytes into the buffer we own.
    let status = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    if status != 0 {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0)?;
    String::from_utf8(buffer[..end].to_vec()).ok()
}
