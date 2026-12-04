//! W3C trace context. A run joins the trace in `TRACEPARENT` when there is
//! one (a recipe that calls recipes, or a caller that traces itself) and
//! passes its own span on to the command the same way.

use std::fmt::Write;
use std::io::Read;

pub const TRACEPARENT_ENV: &str = "TRACEPARENT";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanContext {
    /// 32 lowercase hex digits.
    pub trace_id: String,
    /// 16 lowercase hex digits.
    pub span_id: String,
    pub parent_span_id: Option<String>,
}

impl SpanContext {
    /// A new span: a child of `traceparent` when it is valid, else the root
    /// of a new trace.
    pub fn start(traceparent: Option<&str>) -> SpanContext {
        let random = random_bytes();
        let span_id = hex(&random[16..]);

        match traceparent.and_then(parse_traceparent) {
            Some((trace_id, parent_span_id)) => SpanContext {
                trace_id,
                span_id,
                parent_span_id: Some(parent_span_id),
            },
            None => SpanContext {
                trace_id: hex(&random[..16]),
                span_id,
                parent_span_id: None,
            },
        }
    }

    /// `TRACEPARENT` for the command, naming this span as its parent.
    pub fn traceparent(&self) -> String {
        format!("00-{}-{}-01", self.trace_id, self.span_id)
    }
}

/// `00-<trace id>-<parent span id>-<flags>`, with non-zero ids.
pub fn parse_traceparent(text: &str) -> Option<(String, String)> {
    let mut parts = text.trim().split('-');
    let (version, trace_id, span_id, flags) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);

    let is_hex = |part: &str, length: usize| {
        part.len() == length
            && part
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };
    let is_zero = |part: &str| part.bytes().all(|byte| byte == b'0');
    let is_valid = parts.next().is_none()
        && is_hex(version, 2)
        && version != "ff"
        && is_hex(trace_id, 32)
        && !is_zero(trace_id)
        && is_hex(span_id, 16)
        && !is_zero(span_id)
        && is_hex(flags, 2);

    is_valid.then(|| (trace_id.to_string(), span_id.to_string()))
}

/// 8 random hex digits, e.g. to make a unit name unique.
pub fn random_id() -> String {
    hex(&random_bytes()[..4])
}

fn random_bytes() -> [u8; 24] {
    let mut bytes = [0u8; 24];
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok();

    if !filled {
        // Unique enough for trace ids when /dev/urandom is unreadable.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let seed = nanos ^ (u128::from(std::process::id()) << 64);
        bytes[..16].copy_from_slice(&seed.to_le_bytes());
        bytes[16..].copy_from_slice(&seed.to_be_bytes()[..8]);
    }
    bytes
}

pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}
