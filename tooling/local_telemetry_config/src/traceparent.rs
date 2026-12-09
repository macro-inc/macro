//! W3C `TRACEPARENT` (`00-<trace id>-<span id>-<flags>`) parsing shared by
//! local telemetry tools.

/// Environment variable carrying the caller's W3C trace context.
pub const TRACEPARENT_ENV: &str = "TRACEPARENT";

/// The validated trace and parent span ids parsed from a W3C `TRACEPARENT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceParent {
    /// 32 lowercase hex digits, non-zero.
    pub trace_id: String,
    /// 16 lowercase hex digits, non-zero.
    pub span_id: String,
}

/// Parses a version `00` W3C `TRACEPARENT` (`00-<trace id>-<span id>-<flags>`)
/// with lowercase hex and non-zero trace and span ids.
pub fn parse_traceparent(text: &str) -> Option<TraceParent> {
    let mut parts = text.trim().split('-');
    let (version, trace_id, span_id, flags) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);

    let is_lower_hex = |part: &str, length: usize| {
        part.len() == length
            && part
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };
    let is_zero = |part: &str| part.bytes().all(|byte| byte == b'0');
    let is_valid = parts.next().is_none()
        && version == "00"
        && is_lower_hex(trace_id, 32)
        && !is_zero(trace_id)
        && is_lower_hex(span_id, 16)
        && !is_zero(span_id)
        && is_lower_hex(flags, 2);

    is_valid.then(|| TraceParent {
        trace_id: trace_id.to_owned(),
        span_id: span_id.to_owned(),
    })
}

#[cfg(test)]
mod test;
