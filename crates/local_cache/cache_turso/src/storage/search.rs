//! Bucket scans for the core's Unicode-normalized search. Rows stream from the
//! covering browse index, and a test as strict as the query's token match drops
//! rows no token can match before the core scores the rest, without a limit.
//! Turso's LIKE does a subsequence test several times slower per token, so only
//! the contact search, which must skip decoding records, still filters in SQL,
//! with that looser pattern (a token's characters in order), which keeps every
//! row either match accepts.

use super::{SEARCH_LOAD, SearchProfile, SearchQuery, driver, text};
use crate::{PhysicalResetReason, TursoStorageError, key::RecordKey, sql::Sql};
use cache_core::search::{SearchDocumentRef, TokenMatch};
use turso_core::{Numeric, Row, Value};

pub(super) fn visit_row(
    row: &Row,
    profile: SearchProfile,
    query: &SearchQuery,
    key_buffer: &mut String,
    visit: &mut impl FnMut(SearchDocumentRef<'_>),
) -> Result<(), TursoStorageError> {
    let mut values = row.get_values();
    let (
        Some(Value::Text(typename)),
        Some(Value::Text(id)),
        Some(Value::Text(bucket)),
        Some(Value::Text(search_text)),
        Some(Value::Numeric(Numeric::Integer(timestamp_ms))),
        Some(Value::Text(source_hash)),
        None,
    ) = (
        values.next(),
        values.next(),
        values.next(),
        values.next(),
        values.next(),
        values.next(),
        values.next(),
    )
    else {
        return Err(TursoStorageError::reset(PhysicalResetReason::Corruption));
    };
    if !may_match(query, search_text.as_str()) {
        return Ok(());
    }
    let record_key = RecordKey::borrow_entity(typename.as_str(), id.as_str(), key_buffer)?;
    visit(SearchDocumentRef {
        profile,
        record_key: &record_key,
        bucket: bucket.as_str(),
        search_text: search_text.as_str(),
        timestamp_ms: *timestamp_ms,
        source_hash: source_hash.as_str(),
    });
    Ok(())
}

/// Every row of one profile bucket; [`visit_row`] applies the query.
pub(super) fn statement(profile: SearchProfile, bucket: &str) -> (&'static str, driver::Values) {
    (SEARCH_LOAD, vec![text(profile.as_str()), text(bucket)])
}

/// Whether every token of `query` may occur in `text` as the query's token
/// match says. For a subsequence, a byte-level test: a token whose characters
/// occur in order also has its UTF-8 bytes in order, so this keeps every row
/// the core's character match accepts. For an unbroken run, the core's own
/// test ([`SearchQuery::matches`]), which keeps exactly the rows it accepts.
pub(super) fn may_match(query: &SearchQuery, text: &str) -> bool {
    match query.token_match() {
        TokenMatch::Subsequence => {
            let text = text.as_bytes();
            query.tokens().all(|token| {
                let mut rest = text;
                token.bytes().all(|byte| {
                    match rest.iter().position(|candidate| *candidate == byte) {
                        Some(at) => {
                            rest = rest.get(at + 1..).unwrap_or_default();
                            true
                        }
                        None => false,
                    }
                })
            })
        }
        TokenMatch::UnbrokenRun => query.matches(text),
    }
}

pub(super) fn statement_with_base(
    base: &'static str,
    profile: SearchProfile,
    bucket: &str,
    query: &SearchQuery,
) -> (Sql, driver::Values) {
    let mut sql = Sql::new();
    sql.push(base);
    let mut values = vec![text(profile.as_str()), text(bucket)];
    let mut tokens = query.tokens().peekable();
    if tokens.peek().is_some() {
        sql.push(" AND ((");
        for (index, token) in tokens.enumerate() {
            if index > 0 {
                sql.push(" AND ");
            }
            sql.push("search_text LIKE ? ESCAPE '\\'");
            let mut pattern = String::from("%");
            for character in token.chars() {
                if matches!(character, '%' | '_' | '\\') {
                    pattern.push('\\');
                }
                pattern.push(character);
                pattern.push('%');
            }
            values.push(text(&pattern));
        }
        // SQLite LIKE stops at NUL, while Rust's matching does not. Include
        // these rare rows as a superset and let the ranker decide the match.
        sql.push(") OR instr(search_text, char(0)) > 0)");
    }
    (sql, values)
}
