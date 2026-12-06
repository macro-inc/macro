//! Shared search-term parsing.
//!
//! [`split_search_terms`] tokenizes user input by whitespace while preserving
//! double-quoted phrases, in straight or curly quotes, so callers can build
//! AND-of-terms queries where each quoted span counts as a single phrase term.
//! Used by both the unified dispatch and the channel-only endpoint.
//! [`split_operator_terms`] splits them for the operator readers, keeping a
//! term typed in quotes (`"from:me"`, `"-draft"`, `"OR"`) quoted, so they
//! take it for text to find, and [`typed_terms`] keeps each as typed too.
//! [`drop_wordless_terms`] then removes the terms no indexed text can match,
//! [`take_left_out_terms`] reads the words a minus leaves out, and
//! [`resolve_document_term_matching`] decides how the remaining terms combine
//! on document content.

use macro_user_id::user_id::MacroUserIdStr;
use models_search::{MatchType, TermMatching};
use models_search_cursor::CursorTermMatching;
use opensearch_client::search::documents::{DocumentTermMatching, MIN_TERMS_FOR_DYNAMIC_MATCHING};

use crate::TermMatchingRollout;
use crate::api::search::search_operators::is_or;
use crate::api::search::simple::SearchError;

/// Whether `c` opens or closes a phrase: a straight double quote or a curly
/// one, which phones and Macs type in its place (`“team lunch”`, `„team
/// lunch“`).
fn is_phrase_quote(c: char) -> bool {
    matches!(c, '"' | '“' | '”' | '„')
}

/// Trims a query and rejects one that holds no search term: only whitespace
/// and the double quotes [`split_search_terms`] strips. One character is
/// enough: the query builders match a term under three characters as a whole
/// word in document, chat, call and email content, and expand any other
/// prefix under three characters to a capped number of terms, so a short
/// query costs no more than a common longer word.
pub(in crate::api::search) fn trimmed_query(query: &str) -> Result<&str, SearchError> {
    let query = query.trim();
    if query
        .chars()
        .all(|c| c.is_whitespace() || is_phrase_quote(c))
    {
        return Err(SearchError::EmptyQuery);
    }
    Ok(query)
}

/// A search term as typed, phrase quotes and all, and as it is searched.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::api::search) struct TypedTerm {
    pub typed: String,
    pub text: String,
}

impl TypedTerm {
    /// Whether the term is the `OR` that joins two words or operators: typed
    /// without quotes, since a quoted `"OR"` is the word.
    pub(in crate::api::search) fn is_or(&self) -> bool {
        is_or(&self.typed)
    }

    /// Whether the term is the word `OR`, typed in quotes.
    pub(in crate::api::search) fn is_quoted_or(&self) -> bool {
        is_or(&self.text) && !self.is_or()
    }

    /// Whether the term is text to find whatever it holds: typed in quotes
    /// from its start (`"from:me"`, `"-draft"`), or the word `OR` in quotes.
    /// A quote after an operator's name (`tag:"team offsite"`) or a minus
    /// (`-"team lunch"`) holds that operator's value or the phrase it leaves
    /// out instead.
    pub(in crate::api::search) fn is_quoted(&self) -> bool {
        self.typed.starts_with(is_phrase_quote) || self.is_quoted_or()
    }
}

/// Splits search terms by whitespace outside double-quoted phrases, keeping
/// each as typed and without its quotes.
pub(in crate::api::search) fn typed_terms(terms: &[String]) -> Vec<TypedTerm> {
    let joined = terms.join(" ");
    let mut result = Vec::new();
    let mut typed = String::new();
    let mut text = String::new();
    let mut in_quotes = false;
    for c in joined.chars() {
        if c.is_whitespace() && !in_quotes {
            push_term(&mut result, &mut typed, &mut text);
            continue;
        }
        typed.push(c);
        if is_phrase_quote(c) {
            in_quotes = !in_quotes;
        } else {
            text.push(c);
        }
    }
    push_term(&mut result, &mut typed, &mut text);
    result
}

fn push_term(result: &mut Vec<TypedTerm>, typed: &mut String, text: &mut String) {
    let term = text.trim();
    if !term.is_empty() {
        result.push(TypedTerm {
            typed: typed.trim().to_string(),
            text: term.to_string(),
        });
    }
    typed.clear();
    text.clear();
}

/// Splits search terms by whitespace, preserving double-quoted phrases.
/// e.g. `["hello world"]` → `["hello", "world"]`
/// e.g. `[r#""hello world" test"#]` → `["hello world", "test"]`
/// e.g. `["“hello world” test"]` → `["hello world", "test"]`
pub(in crate::api::search) fn split_search_terms(terms: &[String]) -> Vec<String> {
    typed_terms(terms)
        .into_iter()
        .map(|term| term.text)
        .collect()
}

/// The terms the operator readers read: [`split_search_terms`]'s, except that
/// a term typed in quotes ([`TypedTerm::is_quoted`]) keeps them, in straight
/// quotes (`"from:me"`, `"-draft"`, `"OR"`), so no reader takes it for an
/// operator, a word a minus leaves out or the `OR` that joins. The search
/// takes them off once every reader is done ([`as_searched`]).
pub(in crate::api::search) fn split_operator_terms(terms: &[String]) -> Vec<String> {
    typed_terms(terms)
        .into_iter()
        .map(|term| {
            if term.is_quoted() {
                format!("\"{}\"", term.text)
            } else {
                term.text
            }
        })
        .collect()
}

/// `term` as it is searched: without the quotes [`split_operator_terms`]
/// kept, which are the only straight quotes a split term holds.
pub(in crate::api::search) fn as_searched(term: String) -> String {
    match term
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        Some(text) => text.to_string(),
        None => term,
    }
}

/// The words a channel's name is matched with, from the name term as typed:
/// without the `OR` that joins them, unless no other word with a letter or
/// digit is left, since a channel's name is matched word by word and that
/// `OR` is no word to find. A quoted `OR`, alone or in a phrase, stays.
pub(in crate::api::search) fn channel_name_search_term(terms: &[TypedTerm]) -> String {
    let finds_a_word =
        |term: &TypedTerm| !term.is_or() && term.text.chars().any(char::is_alphanumeric);
    let keeps_ors = !terms.iter().any(finds_a_word);
    terms
        .iter()
        .filter(|term| keeps_ors || !term.is_or())
        .map(|term| term.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Drops the terms the index can never match. The indexed text fields use the
/// standard tokenizer, which turns a term with no letter or digit (`-`, `@`,
/// `&`) into no tokens at all, and one such clause among the ANDed terms makes
/// the whole query match nothing: `OOO - therapy` missed `OOO - therapy`.
/// Regexp and query-string input keep every term, because punctuation is
/// syntax there, and a query made only of such terms is left unchanged.
pub(in crate::api::search) fn drop_wordless_terms(
    terms: Vec<String>,
    match_type: MatchType,
) -> Vec<String> {
    if matches!(match_type, MatchType::Regexp | MatchType::Query) {
        return terms;
    }
    let has_word = |term: &String| term.chars().any(char::is_alphanumeric);
    if !terms.iter().any(has_word) {
        return terms;
    }
    terms.into_iter().filter(has_word).collect()
}

/// Whether an operator's `value` can name something: a letter, a digit, or
/// another non-ASCII character such as an emoji, so `tag:🔥` and `label:🔥`
/// name a tag while ASCII punctuation alone (`tag:-`) stays a word.
pub(in crate::api::search) fn names_something(value: &str) -> bool {
    value
        .chars()
        .any(|c| c.is_alphanumeric() || !(c.is_ascii() || c.is_whitespace()))
}

/// The word or phrase `term` leaves out of a search when a minus starts it:
/// `draft` for `-draft`, `team lunch` for `-"team lunch"`. A minus inside a
/// word (`e-mail`), a term starting with two (`--force`) and a minus before
/// no letter or digit leave nothing out; they stay words.
pub(in crate::api::search) fn left_out(term: &str) -> Option<&str> {
    let body = term.strip_prefix('-')?;
    let names_a_word = !body.starts_with('-') && body.chars().any(char::is_alphanumeric);
    names_a_word.then_some(body)
}

/// Takes the words and phrases a minus leaves out ([`left_out`]) out of
/// `terms`, for a match type that reads plain words. Returns the terms left
/// and the words left out; regexp and query-string input keep every term,
/// since a minus is syntax there.
pub(in crate::api::search) fn take_left_out_terms(
    terms: Vec<String>,
    match_type: MatchType,
) -> (Vec<String>, Vec<String>) {
    if !matches!(match_type, MatchType::Exact | MatchType::Partial) {
        return (terms, Vec::new());
    }
    let mut kept: Vec<String> = Vec::with_capacity(terms.len());
    let mut left_out_terms: Vec<String> = Vec::new();
    for term in terms {
        match left_out(&term) {
            Some(word) => left_out_terms.push(word.to_string()),
            None => kept.push(term),
        }
    }
    (kept, left_out_terms)
}

/// Records on `span` how many terms a search kept and how many
/// [`drop_wordless_terms`] removed. The span declares both fields.
pub(in crate::api::search) fn record_term_counts(
    span: &tracing::Span,
    kept: usize,
    dropped: usize,
) {
    span.record("search.terms", kept);
    span.record("search.dropped_terms", dropped);
}

/// Decide how a search's terms match document content.
///
/// Dynamic matching changes which documents match, so it needs both the
/// request to ask for it and the rollout to allow the caller. A request that
/// does not ask (the SDK, AI tools) never reads the rollout, and neither does
/// a query too short for dynamic matching to change.
///
/// A later page runs the mode its first page ran (`first_page_mode`, carried
/// in the cursor) instead of reading the rollout again. Each process learns a
/// caller's rollout answer on its own, so asking again could switch the mode
/// between two pages of one search. The request still has to ask, so a cursor
/// changes nothing for the SDK or AI tools. For a request that does ask, the
/// cursor decides: the flag is a rollout switch for first pages, not an
/// access check, and a search already under way keeps its mode after the
/// flag changes.
pub(in crate::api::search) async fn resolve_document_term_matching(
    rollout: &dyn TermMatchingRollout,
    caller: &str,
    requested: TermMatching,
    term_count: usize,
    first_page_mode: Option<CursorTermMatching>,
) -> DocumentTermMatching {
    if requested != TermMatching::Dynamic || term_count < MIN_TERMS_FOR_DYNAMIC_MATCHING {
        return DocumentTermMatching::All;
    }
    match first_page_mode {
        Some(CursorTermMatching::All) => return DocumentTermMatching::All,
        Some(CursorTermMatching::Dynamic) => return DocumentTermMatching::Dynamic,
        None => {}
    }
    let Ok(caller) = MacroUserIdStr::parse_from_str(caller) else {
        return DocumentTermMatching::All;
    };
    if rollout.dynamic_enabled_for(caller).await {
        DocumentTermMatching::Dynamic
    } else {
        DocumentTermMatching::All
    }
}

/// The mode to carry in the next page's cursor: the one this page ran, for a
/// search dynamic matching could apply to. Other searches always run strict,
/// so their cursors carry nothing and stay as they were.
pub(in crate::api::search) fn term_matching_for_cursor(
    requested: TermMatching,
    term_count: usize,
    resolved: DocumentTermMatching,
) -> Option<CursorTermMatching> {
    if requested != TermMatching::Dynamic || term_count < MIN_TERMS_FOR_DYNAMIC_MATCHING {
        return None;
    }
    Some(match resolved {
        DocumentTermMatching::All => CursorTermMatching::All,
        DocumentTermMatching::Dynamic => CursorTermMatching::Dynamic,
    })
}

#[cfg(test)]
mod test;
