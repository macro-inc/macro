//! The `Ids` contract.

use std::collections::BTreeSet;

use connector_core::ports::outbound::Ids;

/// Draws in the uniqueness checks.
const DRAWS: usize = 1000;
/// Draws in the entropy checks.
const SAMPLE: usize = 256;
/// Bits a session ID carries at least: it is a bearer capability in a URL.
const SESSION_ID_BITS: usize = 128;
/// The token sizes the `tokens` case asks for.
const TOKEN_BYTES: [usize; 3] = [16, 32, 64];

/// Connection and session IDs never repeat over many draws; session IDs and
/// tokens are URL-safe and carry at least the asked-for entropy.
///
/// Case by case (each panics as `ids/<case>`):
///
/// - `connection_ids`, `session_ids`: no repeats in a thousand draws.
/// - `session_ids`: only RFC 3986 unreserved characters, and at least 128
///   bits' worth of positions that vary between draws.
/// - `tokens`: for each size asked, only unreserved characters, long enough
///   to hold that many bytes, no repeats, and as many varying positions as
///   that many bytes need. An unreserved character carries at most about 6
///   bits, so fewer varying positions can't hold the entropy.
pub fn ids<I: Ids + ?Sized>(ids: &I) {
    connection_ids(ids);
    session_ids(ids);
    tokens(ids);
}

/// RFC 3986 unreserved: safe anywhere in a URL unescaped.
fn url_safe(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// Positions (up to the shortest draw) at which not every draw has the same
/// character.
fn varying_positions(draws: &[String]) -> usize {
    let shortest = draws.iter().map(String::len).min().unwrap_or(0);
    (0..shortest)
        .filter(|&i| {
            let first = draws[0].as_bytes()[i];
            draws.iter().any(|d| d.as_bytes()[i] != first)
        })
        .count()
}

/// Characters needed to carry `bits` at 6 bits per character.
fn chars_for(bits: usize) -> usize {
    bits.div_ceil(6)
}

fn connection_ids<I: Ids + ?Sized>(ids: &I) {
    const CASE: &str = "connection_ids";
    let drawn: BTreeSet<String> = (0..DRAWS).map(|_| ids.connection_id().0).collect();
    assert_eq!(
        drawn.len(),
        DRAWS,
        "ids/{CASE}: connection IDs repeated within {DRAWS} draws"
    );
    assert!(!drawn.contains(""), "ids/{CASE}: a connection ID was empty");
}

fn session_ids<I: Ids + ?Sized>(ids: &I) {
    const CASE: &str = "session_ids";
    let drawn: Vec<String> = (0..DRAWS).map(|_| ids.session_id().0).collect();
    let unique: BTreeSet<&String> = drawn.iter().collect();
    assert_eq!(
        unique.len(),
        DRAWS,
        "ids/{CASE}: session IDs repeated within {DRAWS} draws"
    );
    if let Some(bad) = drawn.iter().find(|d| !url_safe(d)) {
        panic!("ids/{CASE}: session ID {bad:?} is not URL-safe");
    }
    let varying = varying_positions(&drawn[..SAMPLE]);
    assert!(
        varying >= chars_for(SESSION_ID_BITS),
        "ids/{CASE}: session IDs vary in only {varying} positions, too few for \
         {SESSION_ID_BITS} bits"
    );
}

fn tokens<I: Ids + ?Sized>(ids: &I) {
    const CASE: &str = "tokens";
    for bytes in TOKEN_BYTES {
        let drawn: Vec<String> = (0..SAMPLE).map(|_| ids.token(bytes)).collect();
        let needed = chars_for(bytes * 8);
        if let Some(bad) = drawn.iter().find(|d| !url_safe(d)) {
            panic!("ids/{CASE}: token({bytes}) {bad:?} is not URL-safe");
        }
        if let Some(short) = drawn.iter().find(|d| d.len() < needed) {
            panic!(
                "ids/{CASE}: token({bytes}) {short:?} has {} characters, fewer than the \
                 {needed} that {bytes} bytes need",
                short.len()
            );
        }
        let unique: BTreeSet<&String> = drawn.iter().collect();
        assert_eq!(
            unique.len(),
            SAMPLE,
            "ids/{CASE}: token({bytes}) repeated within {SAMPLE} draws"
        );
        let varying = varying_positions(&drawn);
        assert!(
            varying >= needed,
            "ids/{CASE}: token({bytes}) varies in only {varying} positions, fewer than the \
             {needed} that {bytes} random bytes need"
        );
    }
}
