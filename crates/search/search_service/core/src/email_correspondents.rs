//! Autocomplete suggestions for `from:` and `to:` operators in Mail search,
//! backed by the caller's readable `emails` documents and `email_contacts`
//! display names without touching the contacts directory or people cache.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::time::{Duration, Instant};

use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use opensearch_types::search::emails::{
    EmailCorrespondentAggregationArgs, EmailCorrespondentAggregationResult,
    EmailCorrespondentBucket, EmailCorrespondentRole, has_min_correspondent_query_length,
};
use rootcause::Report;
use uuid::Uuid;

use crate::access::SearchInbox;

#[cfg(test)]
mod test;

/// Default maximum suggestions returned per keystroke.
pub const DEFAULT_CORRESPONDENT_LIMIT: usize = 10;

/// Hard maximum suggestions returned per keystroke.
pub const MAX_CORRESPONDENT_LIMIT: usize = 20;

/// Longest query accepted for correspondent autocomplete (in UTF-8 bytes).
const MAX_QUERY_BYTES: usize = 256;

/// Maximum alphanumeric tokens accepted in one correspondent query.
const MAX_QUERY_TOKENS: usize = 8;

/// OpenSearch bucket size for `from:` (`sender` has one address per message).
const FROM_BUCKET_SIZE: usize = 50;

/// OpenSearch per-field bucket size for `to:` (`recipients`, `cc`, `bcc` also
/// carry co-recipients on multi-recipient messages, filtered out after lookup).
const TO_BUCKET_SIZE: usize = 100;

/// Maximum distinct candidate addresses sent to `email_contacts` per request.
const MAX_CANDIDATE_EMAILS: usize = 100;

/// Server-side wall-clock budget for one correspondent suggestion call.
const SUGGEST_TIMEOUT: Duration = Duration::from_secs(3);

/// Which operator is being completed in Mail search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrespondentOperator {
    /// Senders (`from:` / `-from:`).
    From,
    /// Recipients across To, Cc, and Bcc (`to:` / `-to:`).
    To,
}

impl CorrespondentOperator {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::From => "from",
            Self::To => "to",
        }
    }

    fn index_role(self) -> EmailCorrespondentRole {
        match self {
            Self::From => EmailCorrespondentRole::From,
            Self::To => EmailCorrespondentRole::To,
        }
    }

    fn bucket_size(self) -> usize {
        match self {
            Self::From => FROM_BUCKET_SIZE,
            Self::To => TO_BUCKET_SIZE,
        }
    }
}

/// Request arguments for correspondent autocomplete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrespondentQuery {
    pub operator: CorrespondentOperator,
    pub query: String,
    pub limit: Option<u32>,
}

/// One ranked correspondent suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrespondentSuggestion {
    pub email: String,
    pub name: Option<String>,
}

/// A display name recorded for an address in one inbox's `email_contacts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrespondentContactName {
    pub link_id: Uuid,
    pub email: String,
    pub name: String,
}

/// Why correspondent autocomplete failed.
#[derive(Debug)]
pub enum CorrespondentSuggestError {
    /// A backing store read failed.
    Source(Report),
    /// The suggestion lookup exceeded [`SUGGEST_TIMEOUT`].
    TimedOut,
}

/// Outbound reads required by [`EmailCorrespondentsService`].
pub trait EmailCorrespondentSource: Send + Sync {
    /// Every inbox the caller searches (owned, connected, and delegated),
    /// matching unified email search authorization.
    fn search_inboxes(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<SearchInbox>, Report>> + Send;

    /// Aggregated correspondent buckets from the `emails` OpenSearch index.
    fn correspondent_buckets(
        &self,
        args: EmailCorrespondentAggregationArgs,
    ) -> impl Future<Output = Result<EmailCorrespondentAggregationResult, Report>> + Send;

    /// Display names stored in `email_contacts` for `link_ids` and `emails`.
    fn contact_names(
        &self,
        link_ids: &[Uuid],
        emails: &[String],
    ) -> impl Future<Output = Result<Vec<CorrespondentContactName>, Report>> + Send;
}

/// Resolves `from:` and `to:` correspondent suggestions for Mail search.
pub struct EmailCorrespondentsService<Source>(pub Source);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MatchTier {
    ExactAddress,
    ExactLocalOrName,
    LocalOrNamePrefix,
    SegmentOrDomainPrefix,
}

fn clamp_limit(limit: Option<u32>) -> usize {
    match limit {
        Some(raw) => (raw as usize).clamp(1, MAX_CORRESPONDENT_LIMIT),
        None => DEFAULT_CORRESPONDENT_LIMIT,
    }
}

fn is_mailable_address(email: &str) -> bool {
    if email.is_empty() || email.len() > 320 || email.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.starts_with('-')
        || domain.ends_with('-')
    {
        return false;
    }
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !host.is_empty()
        && tld.chars().count() >= 2
        && tld.chars().all(char::is_alphabetic)
        && !tld.eq_ignore_ascii_case("invalid")
}

fn fold_char(c: char) -> char {
    match c {
        '’' | '‘' => '\'',
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'į' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ō' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' => 'u',
        'ñ' | 'ń' => 'n',
        'ç' | 'ć' | 'č' => 'c',
        'ß' => 's',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

/// Lowercases, folds common Latin diacritics and curly apostrophes, drops
/// combining marks, and collapses whitespace runs to single spaces.
fn fold_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_space = false;
    for ch in input.trim().chars() {
        if matches!(
            ch,
            '\u{0300}'..='\u{036F}'
                | '\u{1AB0}'..='\u{1AFF}'
                | '\u{1DC0}'..='\u{1DFF}'
                | '\u{20D0}'..='\u{20FF}'
                | '\u{FE20}'..='\u{FE2F}'
        ) {
            continue;
        }
        if ch.is_whitespace() {
            if !out.is_empty() {
                in_space = true;
            }
            continue;
        }
        if in_space {
            out.push(' ');
            in_space = false;
        }
        for lower in ch.to_lowercase() {
            out.push(fold_char(lower));
        }
    }
    out
}

fn alphanumeric_tokens(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect()
}

fn is_noreply_family(query: &str) -> bool {
    (query.len() >= 3 && "noreply".starts_with(query))
        || (query.len() >= 4 && "no-reply".starts_with(query))
}

fn match_tier(email: &str, name: Option<&str>, raw_query: &str) -> Option<MatchTier> {
    let q = fold_text(raw_query);
    if q.is_empty() {
        return None;
    }
    let (local, domain) = email.split_once('@')?;
    let has_whitespace = q.chars().any(char::is_whitespace);

    if q.starts_with('@') {
        let domain_q = q.trim_start_matches('@').trim();
        if domain_q.is_empty() {
            return None;
        }
        if domain == domain_q {
            return Some(MatchTier::ExactLocalOrName);
        }
        if !domain_q.chars().any(char::is_whitespace) && domain.starts_with(domain_q) {
            return Some(MatchTier::SegmentOrDomainPrefix);
        }
        let q_tokens = alphanumeric_tokens(domain_q);
        let domain_tokens = alphanumeric_tokens(domain);
        if !q_tokens.is_empty()
            && q_tokens
                .iter()
                .all(|qt| domain_tokens.iter().any(|dt| dt.starts_with(qt)))
        {
            return Some(MatchTier::SegmentOrDomainPrefix);
        }
        return None;
    }

    if q.contains('@') && !has_whitespace {
        if email == q {
            return Some(MatchTier::ExactAddress);
        }
        if email.starts_with(&q) {
            return Some(MatchTier::LocalOrNamePrefix);
        }
        return None;
    }

    let folded_name = name.map(fold_text).filter(|n| !n.is_empty());
    if local == q || folded_name.as_deref() == Some(q.as_str()) {
        return Some(MatchTier::ExactLocalOrName);
    }

    if !has_whitespace && is_noreply_family(&q) {
        let collapsed_local = local.replace(['-', '_'], "");
        let collapsed_q = q.replace(['-', '_'], "");
        if collapsed_local == collapsed_q {
            return Some(MatchTier::ExactLocalOrName);
        }
        if collapsed_local.starts_with(&collapsed_q) {
            return Some(MatchTier::LocalOrNamePrefix);
        }
    }

    let q_tokens = alphanumeric_tokens(&q);
    if q_tokens.is_empty() {
        return None;
    }
    let name_tokens = folded_name
        .as_deref()
        .map(alphanumeric_tokens)
        .unwrap_or_default();

    if (!has_whitespace && local.starts_with(&q))
        || folded_name.as_deref().is_some_and(|n| n.starts_with(&q))
        || (!name_tokens.is_empty()
            && q_tokens
                .iter()
                .all(|qt| name_tokens.iter().any(|nt| nt.starts_with(qt))))
    {
        return Some(MatchTier::LocalOrNamePrefix);
    }

    if !has_whitespace && domain.starts_with(&q) {
        return Some(MatchTier::SegmentOrDomainPrefix);
    }

    let local_tokens = alphanumeric_tokens(local);
    let domain_tokens = alphanumeric_tokens(domain);
    let matches_all = q_tokens.iter().all(|qt| {
        local_tokens.iter().any(|lt| lt.starts_with(qt))
            || domain_tokens.iter().any(|dt| dt.starts_with(qt))
            || name_tokens.iter().any(|nt| nt.starts_with(qt))
    });
    matches_all.then_some(MatchTier::SegmentOrDomainPrefix)
}

impl<Source: EmailCorrespondentSource> EmailCorrespondentsService<Source> {
    /// Suggests ranked correspondents from the caller's readable non-deleting
    /// inboxes (`owned`, `connected`, and `delegated`). Never records typed
    /// query text, user IDs, or email addresses in spans or logs.
    #[tracing::instrument(
        name = "search.suggest_email_correspondents",
        skip_all,
        fields(
            search.operator = request.operator.as_str(),
            search.query_bytes = tracing::field::Empty,
            search.limit = tracing::field::Empty,
            search.link_count = tracing::field::Empty,
            search.bucket_count = tracing::field::Empty,
            search.result_count = tracing::field::Empty,
            search.links_ms = tracing::field::Empty,
            search.opensearch_ms = tracing::field::Empty,
            search.contacts_ms = tracing::field::Empty,
            search.timed_out = tracing::field::Empty,
        )
    )]
    pub async fn suggest(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        request: CorrespondentQuery,
    ) -> Result<Vec<CorrespondentSuggestion>, CorrespondentSuggestError> {
        let span = tracing::Span::current();
        let trimmed = request.query.trim();
        let limit = clamp_limit(request.limit);
        span.record("search.query_bytes", trimmed.len());
        span.record("search.limit", limit);

        if trimmed.is_empty()
            || trimmed.len() > MAX_QUERY_BYTES
            || !has_min_correspondent_query_length(trimmed)
            || alphanumeric_tokens(trimmed).len() > MAX_QUERY_TOKENS
        {
            span.record("search.link_count", 0usize);
            span.record("search.bucket_count", 0usize);
            span.record("search.result_count", 0usize);
            span.record("search.timed_out", false);
            return Ok(Vec::new());
        }

        let query = trimmed.to_string();
        let operator = request.operator;
        match tokio::time::timeout(
            SUGGEST_TIMEOUT,
            self.suggest_inner(user, operator, &query, limit),
        )
        .await
        {
            Ok(Ok((results, index_timed_out))) => {
                span.record("search.timed_out", index_timed_out);
                Ok(results)
            }
            Ok(Err(error)) => {
                span.record("search.timed_out", false);
                Err(error)
            }
            Err(_) => {
                span.record("search.timed_out", true);
                Err(CorrespondentSuggestError::TimedOut)
            }
        }
    }

    async fn suggest_inner(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        operator: CorrespondentOperator,
        query: &str,
        limit: usize,
    ) -> Result<(Vec<CorrespondentSuggestion>, bool), CorrespondentSuggestError> {
        let span = tracing::Span::current();

        let links_started = Instant::now();
        let inboxes = self
            .0
            .search_inboxes(user)
            .await
            .map_err(CorrespondentSuggestError::Source)?;
        span.record(
            "search.links_ms",
            u64::try_from(links_started.elapsed().as_millis()).unwrap_or(u64::MAX),
        );

        let mut seen_links = HashSet::new();
        let mut readable_links = Vec::new();
        for inbox in inboxes {
            if !inbox.deleting && seen_links.insert(inbox.link_id) {
                readable_links.push(inbox.link_id);
            }
        }
        span.record("search.link_count", readable_links.len());

        if readable_links.is_empty() {
            span.record("search.bucket_count", 0usize);
            span.record("search.result_count", 0usize);
            return Ok((Vec::new(), false));
        }

        let os_started = Instant::now();
        let aggregation = self
            .0
            .correspondent_buckets(EmailCorrespondentAggregationArgs {
                link_ids: readable_links.iter().map(Uuid::to_string).collect(),
                role: operator.index_role(),
                query: query.to_string(),
                bucket_size: operator.bucket_size(),
            })
            .await
            .map_err(CorrespondentSuggestError::Source)?;
        let index_timed_out = aggregation.timed_out;
        let buckets = aggregation.buckets;
        span.record(
            "search.opensearch_ms",
            u64::try_from(os_started.elapsed().as_millis()).unwrap_or(u64::MAX),
        );
        span.record("search.bucket_count", buckets.len());

        let address_only_query = query.contains('@') && !query.chars().any(char::is_whitespace);
        let mailable_buckets: Vec<EmailCorrespondentBucket> = buckets
            .into_iter()
            .filter_map(|mut bucket| {
                bucket.email = bucket.email.trim().to_lowercase();
                if !is_mailable_address(&bucket.email) {
                    return None;
                }
                if address_only_query && match_tier(&bucket.email, None, query).is_none() {
                    return None;
                }
                Some(bucket)
            })
            .take(MAX_CANDIDATE_EMAILS)
            .collect();

        if mailable_buckets.is_empty() {
            span.record("search.contacts_ms", 0u64);
            span.record("search.result_count", 0usize);
            return Ok((Vec::new(), index_timed_out));
        }

        let candidate_emails: Vec<String> = mailable_buckets
            .iter()
            .map(|bucket| bucket.email.clone())
            .collect();

        let contacts_started = Instant::now();
        let contact_rows = self
            .0
            .contact_names(&readable_links, &candidate_emails)
            .await
            .map_err(CorrespondentSuggestError::Source)?;
        span.record(
            "search.contacts_ms",
            u64::try_from(contacts_started.elapsed().as_millis()).unwrap_or(u64::MAX),
        );

        let link_priority: HashMap<Uuid, usize> = readable_links
            .iter()
            .enumerate()
            .map(|(idx, id)| (*id, idx))
            .collect();
        let mut names_by_email: HashMap<String, (usize, String)> = HashMap::new();
        for row in contact_rows {
            let Some(&priority) = link_priority.get(&row.link_id) else {
                continue;
            };
            let email = row.email.trim().to_lowercase();
            let trimmed_name = row.name.trim();
            if trimmed_name.is_empty() || trimmed_name.eq_ignore_ascii_case(&email) {
                continue;
            }
            match names_by_email.get(&email) {
                Some((existing_priority, _)) if *existing_priority <= priority => {}
                _ => {
                    names_by_email.insert(email, (priority, trimmed_name.to_string()));
                }
            }
        }

        let mut ranked: Vec<(MatchTier, Option<i64>, u64, CorrespondentSuggestion)> =
            Vec::with_capacity(mailable_buckets.len());
        let mut seen_emails = HashSet::with_capacity(mailable_buckets.len());
        for bucket in mailable_buckets {
            if !seen_emails.insert(bucket.email.clone()) {
                continue;
            }
            let name = names_by_email.remove(&bucket.email).map(|(_, n)| n);
            let Some(tier) = match_tier(&bucket.email, name.as_deref(), query) else {
                continue;
            };
            ranked.push((
                tier,
                bucket.latest_sent_at_millis,
                bucket.doc_count,
                CorrespondentSuggestion {
                    email: bucket.email,
                    name,
                },
            ));
        }

        ranked.sort_by(|a, b| {
            (a.0, Reverse(a.1), Reverse(a.2), &a.3.email).cmp(&(
                b.0,
                Reverse(b.1),
                Reverse(b.2),
                &b.3.email,
            ))
        });

        let results: Vec<CorrespondentSuggestion> = ranked
            .into_iter()
            .take(limit)
            .map(|(_, _, _, suggestion)| suggestion)
            .collect();
        span.record("search.result_count", results.len());
        Ok((results, index_timed_out))
    }
}
