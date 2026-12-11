//! Listing the pull request records a caller can see, for Soup's foreign entity leg.

mod review_metadata;
#[cfg(test)]
mod test;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use filter_ast::Expr;
use item_filters::ast::{
    LiteralTree,
    foreign_entity::ForeignEntityLiteral,
    github_pull_request::{GithubPullRequestLiteral, GithubPullRequestReviewStatus},
};
use pagination_types::SimpleSortMethod;
use uuid::Uuid;
use {
    foreign_entity_core::models::ForeignEntity, foreign_entity_core::models::SourceId,
    foreign_entity_core::ports::ForeignEntityListQuery,
};

use super::PgGithubPullRequestRepo;
use github_pull_requests_core::{
    models::{
        GITHUB_PULL_REQUEST_FOREIGN_ENTITY_SOURCE, GithubPullRequestReviewDecision,
        GithubPullRequestSortDirection,
    },
    ports::GithubPullRequestListingRepository,
};

struct ListingQuery<'a> {
    source_ids: &'a [String],
    source_auth_entities: &'a [String],
    sort_method: SimpleSortMethod,
    filter_jsonpath: Option<&'a str>,
    /// Macro user id used to scope the per-user notification state predicates.
    /// When a notification filter is requested but this is `None`, nothing matches.
    notification_user_id: Option<&'a str>,
    /// Accepted sets of states present on the entity (unseen=1, seen=2, done=4).
    /// None means no notification filter; an empty list matches nothing.
    notification_sets: Option<&'a [i32]>,
    cursor_id: Option<Uuid>,
    cursor_value: Option<DateTime<Utc>>,
    limit: i64,
    /// Keeps only pull requests whose typed columns match this jsonpath.
    github_pull_request_jsonpath: Option<&'a str>,
    /// Keeps only pull requests whose search text matches this `ILIKE` pattern, through the
    /// trigram index. Only the general scan reads it; exact hydration gets the search in
    /// `github_pull_request_jsonpath`.
    search_pattern: Option<&'a str>,
    /// Smallest sort value first, with the cursor paging toward larger values.
    ascending: bool,
    /// Exact hydration preserves source-scoped IDs instead of deduplicating by GitHub key.
    entity_ids: Option<&'a [Uuid]>,
}

/// Only positive ID disjunctions denote an exact hydration request. Broader filters
/// retain the normal one-row-per-PR listing semantics.
fn exact_entity_ids(expr: &Expr<ForeignEntityLiteral>) -> Option<Vec<Uuid>> {
    match expr {
        Expr::Literal(ForeignEntityLiteral::Id(id)) => Some(vec![*id]),
        Expr::Or(left, right) => {
            let mut ids = exact_entity_ids(left)?;
            ids.extend(exact_entity_ids(right)?);
            Some(ids)
        }
        _ => None,
    }
}

fn source_id_parts(source_ids: &[SourceId]) -> (Vec<String>, Vec<String>) {
    source_ids
        .iter()
        .map(|source_id| (source_id.id.clone(), source_id.auth_entity.clone()))
        .unzip()
}

/// A participant or mixed metadata/notification subtree cannot be lifted safely.
/// Pure notification subtrees support AND, OR, and NOT.
struct UnsupportedHoistedFilter;

/// Filters lifted off the top-level AND spine into dedicated SQL predicates because they cannot be
/// expressed in the metadata jsonpath (they need indexed-containment or notification-table joins).
#[derive(Default)]
struct HoistedForeignEntityFilters {
    includes_me: bool,
    // A truth table over the eight possible sets of notification states present
    // on an entity. AND combines truth tables, not row-level state predicates:
    // an unseen literal and a seen literal can match different notifications.
    notification_matches: Option<u8>,
    jsonpath: Option<String>,
}

impl HoistedForeignEntityFilters {
    fn and(self, other: Self) -> Self {
        Self {
            includes_me: self.includes_me || other.includes_me,
            notification_matches: match (self.notification_matches, other.notification_matches) {
                (Some(a), Some(b)) => Some(a & b),
                (a, b) => a.or(b),
            },
            jsonpath: match (self.jsonpath, other.jsonpath) {
                (Some(a), Some(b)) => Some(format!("({a} && {b})")),
                (a, b) => a.or(b),
            },
        }
    }
}

fn notification_matches(expr: &Expr<ForeignEntityLiteral>, present: u8) -> Option<bool> {
    match expr {
        Expr::Literal(ForeignEntityLiteral::NotificationState(state)) => {
            use item_filters::NotificationState::*;
            let bit = match state {
                Unseen => 1,
                Seen => 2,
                Done => 4,
            };
            Some(present & bit != 0)
        }
        Expr::And(a, b) => {
            let (a, b) = (
                notification_matches(a, present)?,
                notification_matches(b, present)?,
            );
            Some(a && b)
        }
        Expr::Or(a, b) => {
            let (a, b) = (
                notification_matches(a, present)?,
                notification_matches(b, present)?,
            );
            Some(a || b)
        }
        Expr::Not(expr) => notification_matches(expr, present).map(|v| !v),
        _ => None,
    }
}

fn notification_truth_table(expr: &Expr<ForeignEntityLiteral>) -> Option<u8> {
    (0..8).try_fold(0, |table, present| {
        notification_matches(expr, present).map(|matches| table | (u8::from(matches) << present))
    })
}

/// Literals that cannot be represented in the metadata jsonpath and must be lifted into dedicated
/// SQL predicates instead.
fn is_hoisted_literal(literal: &ForeignEntityLiteral) -> bool {
    matches!(
        literal,
        ForeignEntityLiteral::IncludesMe | ForeignEntityLiteral::NotificationState(_)
    )
}

fn contains_hoisted_literal(expr: &Expr<ForeignEntityLiteral>) -> bool {
    match expr {
        Expr::And(left, right) | Expr::Or(left, right) => {
            contains_hoisted_literal(left) || contains_hoisted_literal(right)
        }
        Expr::Not(inner) => contains_hoisted_literal(inner),
        Expr::Literal(literal) => is_hoisted_literal(literal),
    }
}

/// Lift participant predicates and pure notification subtrees off the AND spine.
/// Notification subtrees preserve their full boolean expression through a truth table;
/// other literals remain in the metadata jsonpath. Mixed OR/NOT subtrees fail closed.
fn extract_hoisted_filters(
    expr: &Expr<ForeignEntityLiteral>,
) -> Result<HoistedForeignEntityFilters, UnsupportedHoistedFilter> {
    if let Some(table) = notification_truth_table(expr) {
        return Ok(HoistedForeignEntityFilters {
            notification_matches: Some(table),
            ..Default::default()
        });
    }
    match expr {
        Expr::And(left, right) => {
            Ok(extract_hoisted_filters(left)?.and(extract_hoisted_filters(right)?))
        }
        Expr::Literal(ForeignEntityLiteral::IncludesMe) => Ok(HoistedForeignEntityFilters {
            includes_me: true,
            ..Default::default()
        }),
        other => {
            if contains_hoisted_literal(other) {
                Err(UnsupportedHoistedFilter)
            } else {
                Ok(HoistedForeignEntityFilters {
                    jsonpath: Some(foreign_entity_expr_jsonpath(other)),
                    ..Default::default()
                })
            }
        }
    }
}

fn foreign_entity_expr_jsonpath(expr: &Expr<ForeignEntityLiteral>) -> String {
    match expr {
        Expr::And(left, right) => format!(
            "({} && {})",
            foreign_entity_expr_jsonpath(left),
            foreign_entity_expr_jsonpath(right)
        ),
        Expr::Or(left, right) => format!(
            "({} || {})",
            foreign_entity_expr_jsonpath(left),
            foreign_entity_expr_jsonpath(right)
        ),
        Expr::Not(inner) => format!("(!{})", foreign_entity_expr_jsonpath(inner)),
        Expr::Literal(literal) => foreign_entity_literal_jsonpath(literal),
    }
}

fn foreign_entity_literal_jsonpath(literal: &ForeignEntityLiteral) -> String {
    match literal {
        ForeignEntityLiteral::Id(id) => jsonpath_text_eq("id", &id.to_string()),
        ForeignEntityLiteral::ForeignEntityId(id) => jsonpath_text_eq("foreignEntityId", id),
        ForeignEntityLiteral::ForeignEntitySource(source) => {
            jsonpath_text_eq("foreignEntitySource", source)
        }
        // IncludesMe and the notification literals are hoisted into dedicated SQL predicates by
        // extract_hoisted_filters and never reach the jsonpath; if one slips through, match nothing
        // rather than everything.
        ForeignEntityLiteral::IncludesMe | ForeignEntityLiteral::NotificationState(_) => {
            "(1 == 0)".to_string()
        }
    }
}

fn github_pull_request_expr_jsonpath(expr: &Expr<GithubPullRequestLiteral>) -> String {
    match expr {
        Expr::And(left, right) => format!(
            "({} && {})",
            github_pull_request_expr_jsonpath(left),
            github_pull_request_expr_jsonpath(right)
        ),
        Expr::Or(left, right) => format!(
            "({} || {})",
            github_pull_request_expr_jsonpath(left),
            github_pull_request_expr_jsonpath(right)
        ),
        Expr::Not(inner) => format!("(!{})", github_pull_request_expr_jsonpath(inner)),
        Expr::Literal(literal) => github_pull_request_literal_jsonpath(literal),
    }
}

fn github_pull_request_literal_jsonpath(literal: &GithubPullRequestLiteral) -> String {
    match literal {
        GithubPullRequestLiteral::RepositoryId(id) => format!("($.repositoryId == {id})"),
        GithubPullRequestLiteral::Author(id) => jsonpath_text_eq("authorId", id),
        GithubPullRequestLiteral::Status(state) => jsonpath_text_eq("status", state.as_str()),
        GithubPullRequestLiteral::Involves(id) => jsonpath_array_contains("participants", id),
        GithubPullRequestLiteral::ReviewRequested(id) => {
            jsonpath_array_contains("requestedReviewers", id)
        }
        GithubPullRequestLiteral::Draft(draft) => format!("($.draft == {draft})"),
        GithubPullRequestLiteral::Assignee(id) => jsonpath_array_contains("assignees", id),
        GithubPullRequestLiteral::Label(name) => jsonpath_array_contains("labels", name),
        GithubPullRequestLiteral::ReviewStatus(status) => {
            let decision = match status {
                GithubPullRequestReviewStatus::None => return "($.reviewCount == 0)".to_string(),
                GithubPullRequestReviewStatus::Required => {
                    GithubPullRequestReviewDecision::ReviewRequired
                }
                GithubPullRequestReviewStatus::Approved => {
                    GithubPullRequestReviewDecision::Approved
                }
                GithubPullRequestReviewStatus::ChangesRequested => {
                    GithubPullRequestReviewDecision::ChangesRequested
                }
            };
            jsonpath_text_eq("reviewDecision", decision.as_str())
        }
        GithubPullRequestLiteral::ReviewedBy(id) => jsonpath_array_contains("reviewers", id),
        GithubPullRequestLiteral::Search(text) => {
            // Postgres text cannot hold NUL, so a jsonpath carrying one fails to parse.
            let text = jsonpath_string(&text.replace('\0', ""));
            // `q` matches the text literally, so regex characters in a search mean themselves.
            format!(
                "($.title like_regex {text} flag \"iq\" \
                 || $.repository like_regex {text} flag \"iq\" \
                 || $.number like_regex {text} flag \"q\" \
                 || $.authorLogin like_regex {text} flag \"iq\")"
            )
        }
    }
}

/// Lift the filter's one search on its AND spine into an `ILIKE` pattern for the trigram
/// index, returning the rest of the filter. A filter with no search, several, or one under OR or
/// NOT keeps every search in its jsonpath.
fn lift_search(
    filter: Expr<GithubPullRequestLiteral>,
) -> (Option<String>, Option<Expr<GithubPullRequestLiteral>>) {
    fn conjuncts(
        expr: Expr<GithubPullRequestLiteral>,
        into: &mut Vec<Expr<GithubPullRequestLiteral>>,
    ) {
        match expr {
            Expr::And(left, right) => {
                conjuncts(*left, into);
                conjuncts(*right, into);
            }
            other => into.push(other),
        }
    }
    fn searches_on_spine(expr: &Expr<GithubPullRequestLiteral>) -> usize {
        match expr {
            Expr::And(left, right) => searches_on_spine(left) + searches_on_spine(right),
            Expr::Literal(GithubPullRequestLiteral::Search(_)) => 1,
            _ => 0,
        }
    }
    if searches_on_spine(&filter) != 1 {
        return (None, Some(filter));
    }
    let mut parts = Vec::new();
    conjuncts(filter, &mut parts);
    let mut text = None;
    let rest = parts
        .into_iter()
        .filter_map(|part| match part {
            Expr::Literal(GithubPullRequestLiteral::Search(search)) => {
                text = Some(search);
                None
            }
            other => Some(other),
        })
        .reduce(Expr::and);
    (text.as_deref().map(ilike_contains_pattern), rest)
}

/// An `ILIKE` pattern matching text that contains `text` literally: `%`, `_` and the escape
/// character mean themselves. Postgres text cannot hold NUL, so NUL is dropped.
fn ilike_contains_pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len() + 2);
    pattern.push('%');
    for character in text.chars() {
        match character {
            '\0' => {}
            '%' | '_' | '\\' => {
                pattern.push('\\');
                pattern.push(character);
            }
            other => pattern.push(other),
        }
    }
    pattern.push('%');
    pattern
}

fn jsonpath_string(value: &str) -> String {
    serde_json::to_string(value).expect("serializing a string literal to JSON should not fail")
}

fn jsonpath_array_contains(field_name: &str, expected_value: &str) -> String {
    format!("($.{field_name}[*] == {})", jsonpath_string(expected_value))
}

fn jsonpath_text_eq(field_name: &str, expected_value: &str) -> String {
    format!("($.{field_name} == {})", jsonpath_string(expected_value))
}

impl PgGithubPullRequestRepo {
    async fn fetch_listing(
        &self,
        query: ListingQuery<'_>,
    ) -> Result<Vec<ForeignEntity>, sqlx::Error> {
        if query.entity_ids.is_some() {
            return self.fetch_exact_listing(query).await;
        }

        let ListingQuery {
            source_ids,
            source_auth_entities,
            sort_method,
            filter_jsonpath,
            notification_user_id,
            notification_sets,
            cursor_id,
            cursor_value,
            limit,
            github_pull_request_jsonpath,
            search_pattern,
            ascending,
            entity_ids: _,
        } = query;
        let sort_method = sort_method.to_string();

        let mut tx = self.pool.begin().await?;
        // A page whose filters match few records still walks its sources' records until it
        // fills, up to all of them; the read replica's pool sets no timeout of its own.
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await?;
        // A custom plan folds the sort, direction, cursor and search parameters into the
        // predicates the scope indexes and the trigram index match; a generic plan cannot.
        sqlx::query!("SET LOCAL plan_cache_mode = force_custom_plan")
            .execute(&mut *tx)
            .await?;
        // Each source's records are walked in page order through
        // `idx_foreign_entity_github_scope_updated` or `idx_foreign_entity_github_scope_created`,
        // stopping at the page size. A record is kept only when no record of the same pull
        // request in a requested source ranks ahead of it (sort value, then record update time,
        // then id), so every source yields only the records a whole-set dedupe would keep, and
        // the first page-size of each source's walk is enough.
        let entities = sqlx::query_as!(
            ForeignEntity,
            r#"
            WITH source_ids AS (
                SELECT DISTINCT stored_for_id, stored_for_auth_entity
                FROM UNNEST($1::text[], $2::text[])
                    AS source_rows(stored_for_id, stored_for_auth_entity)
            )
            SELECT
                page.id as "id!: Uuid",
                page.foreign_entity_id as "foreign_entity_id!: String",
                page.foreign_entity_source as "foreign_entity_source!: String",
                page.metadata as "metadata!: serde_json::Value",
                page.stored_for_id as "stored_for_id!: String",
                page.stored_for_auth_entity as "stored_for_auth_entity!: String",
                page.created_at as "created_at!: DateTime<Utc>",
                page.updated_at as "updated_at!: DateTime<Utc>"
            FROM source_ids s
            CROSS JOIN LATERAL (
                SELECT candidate.*
                FROM (
                    SELECT
                        fe.id,
                        fe.foreign_entity_id,
                        fe.foreign_entity_source,
                        fe.metadata,
                        fe.stored_for_id,
                        fe.stored_for_auth_entity,
                        fe.created_at,
                        fe.updated_at,
                        CASE $3::text
                            WHEN 'created_at' THEN fe.created_at
                            ELSE fe.updated_at
                        END AS sort_at
                    FROM foreign_entity fe
                    LEFT JOIN github_pull_request gpr ON gpr.github_key = fe.foreign_entity_id
                    WHERE fe.foreign_entity_source = 'github_pull_request'
                      AND fe.stored_for_id = s.stored_for_id
                      AND fe.stored_for_auth_entity = s.stored_for_auth_entity
                      AND (
                        $4::text IS NULL
                        OR jsonb_path_match(
                            jsonb_build_object(
                                'id', fe.id::text,
                                'foreignEntityId', fe.foreign_entity_id,
                                'foreignEntitySource', fe.foreign_entity_source
                            ),
                            ($4::text)::jsonpath
                        )
                      )
                      AND (
                        $10::text IS NULL
                        OR (gpr.github_key IS NOT NULL AND jsonb_path_match(
                            jsonb_build_object(
                                'repositoryId', gpr.repository_id,
                                'authorId', gpr.author_github_user_id,
                                'status', gpr.status,
                                'draft', gpr.draft,
                                'requestedReviewers', to_jsonb(gpr.requested_reviewer_github_user_ids),
                                'participants', to_jsonb(gpr.participant_github_user_ids),
                                'assignees', jsonb_path_query_array(gpr.assignees, '$[*].githubUserId'),
                                'labels', jsonb_path_query_array(gpr.labels, '$[*].name'),
                                'reviewers', jsonb_path_query_array(gpr.reviews, '$[*].reviewerGithubUserId'),
                                'reviewDecision', gpr.review_decision,
                                'reviewCount', jsonb_array_length(gpr.reviews),
                                'title', gpr.title,
                                'repository', gpr.owner || '/' || gpr.repo,
                                'number', gpr.number::text,
                                'authorLogin', gpr.author_login
                            ),
                            ($10::text)::jsonpath
                        ))
                      )
                      -- Spelled as in idx_github_pull_request_search_trgm, or it cannot serve.
                      AND (
                        $12::text IS NULL
                        OR (COALESCE(gpr.title, '') || E'\n' || gpr.owner || '/' || gpr.repo
                            || E'\n' || gpr.number::text || E'\n' || COALESCE(gpr.author_login, ''))
                            ILIKE $12::text
                      )
                      AND (
                        $8::int[] IS NULL
                        OR ($9::text IS NOT NULL AND (
                            SELECT COALESCE(bit_or(CASE un.state
                                WHEN 'unseen' THEN 1 WHEN 'seen' THEN 2 WHEN 'done' THEN 4 END), 0)
                            FROM user_notification un
                            WHERE un.user_id = $9::text
                              AND un.deleted_at IS NULL
                              AND un.event_item_type = 'foreign_entity'
                              AND un.event_item_id = fe.id::text
                        ) = ANY($8::int[]))
                      )
                      -- The typed-row filters hold for every record of the pull request alike;
                      -- the record filters are checked on the competing record itself.
                      AND NOT EXISTS (
                        SELECT 1
                        FROM foreign_entity better
                        JOIN source_ids bs
                          ON bs.stored_for_id = better.stored_for_id
                         AND bs.stored_for_auth_entity = better.stored_for_auth_entity
                        WHERE better.foreign_entity_id = fe.foreign_entity_id
                          AND better.foreign_entity_source = 'github_pull_request'
                          AND better.id <> fe.id
                          AND (
                            CASE $3::text
                                WHEN 'created_at' THEN better.created_at
                                ELSE better.updated_at
                            END,
                            better.updated_at,
                            better.id
                          ) > (
                            CASE $3::text
                                WHEN 'created_at' THEN fe.created_at
                                ELSE fe.updated_at
                            END,
                            fe.updated_at,
                            fe.id
                          )
                          AND (
                            $4::text IS NULL
                            OR jsonb_path_match(
                                jsonb_build_object(
                                    'id', better.id::text,
                                    'foreignEntityId', better.foreign_entity_id,
                                    'foreignEntitySource', better.foreign_entity_source
                                ),
                                ($4::text)::jsonpath
                            )
                          )
                          AND (
                            $8::int[] IS NULL
                            OR ($9::text IS NOT NULL AND (
                                SELECT COALESCE(bit_or(CASE un.state
                                    WHEN 'unseen' THEN 1 WHEN 'seen' THEN 2 WHEN 'done' THEN 4 END), 0)
                                FROM user_notification un
                                WHERE un.user_id = $9::text
                                  AND un.deleted_at IS NULL
                                  AND un.event_item_type = 'foreign_entity'
                                  AND un.event_item_id = better.id::text
                            ) = ANY($8::int[]))
                          )
                      )
                ) candidate
                WHERE $5::timestamptz IS NULL
                   OR ($11::bool AND (candidate.sort_at, candidate.id) > ($5::timestamptz, $6::uuid))
                   OR (NOT $11::bool AND (candidate.sort_at, candidate.id) < ($5::timestamptz, $6::uuid))
                ORDER BY
                    CASE WHEN $11::bool THEN candidate.sort_at END ASC,
                    CASE WHEN $11::bool THEN candidate.id END ASC,
                    candidate.sort_at DESC,
                    candidate.id DESC
                LIMIT $7
            ) page
            ORDER BY
                CASE WHEN $11::bool THEN page.sort_at END ASC,
                CASE WHEN $11::bool THEN page.id END ASC,
                page.sort_at DESC,
                page.id DESC
            LIMIT $7
            "#,
            source_ids,
            source_auth_entities,
            sort_method,
            filter_jsonpath,
            cursor_value,
            cursor_id,
            limit,
            notification_sets,
            notification_user_id,
            github_pull_request_jsonpath,
            ascending,
            search_pattern,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(entities)
    }

    // Exact hydration starts from requested IDs so generic and stale-statistics plans
    // cannot scan a whole source before applying the primary-key predicate.
    async fn fetch_exact_listing(
        &self,
        query: ListingQuery<'_>,
    ) -> Result<Vec<ForeignEntity>, sqlx::Error> {
        let ListingQuery {
            source_ids,
            source_auth_entities,
            sort_method,
            filter_jsonpath,
            notification_user_id,
            notification_sets,
            cursor_id,
            cursor_value,
            limit,
            github_pull_request_jsonpath,
            search_pattern: _,
            ascending,
            entity_ids,
        } = query;
        let sort_method = sort_method.to_string();

        sqlx::query_as!(
            ForeignEntity,
            r#"
            WITH source_ids AS (
                SELECT DISTINCT stored_for_id, stored_for_auth_entity
                FROM UNNEST($1::text[], $2::text[])
                    AS source_rows(stored_for_id, stored_for_auth_entity)
            ),
            requested_ids AS (
                SELECT DISTINCT id FROM unnest($13::uuid[]) AS input_ids(id)
            ),
            deduped AS (
                SELECT DISTINCT ON (fe.foreign_entity_source, fe.foreign_entity_id, fe.id)
                    fe.id,
                    fe.foreign_entity_id,
                    fe.foreign_entity_source,
                    fe.metadata,
                    fe.stored_for_id,
                    fe.stored_for_auth_entity,
                    fe.created_at,
                    fe.updated_at,
                    CASE $3::text
                        WHEN 'created_at' THEN fe.created_at
                        ELSE fe.updated_at
                    END AS sort_at
                FROM requested_ids requested
                JOIN LATERAL (
                    SELECT id, foreign_entity_id, foreign_entity_source, metadata,
                           stored_for_id, stored_for_auth_entity, created_at, updated_at
                    FROM foreign_entity
                    WHERE id = requested.id
                    OFFSET 0
                ) fe ON true
                LEFT JOIN LATERAL (
                    SELECT github_key, repository_id, author_github_user_id,
                           status, draft, requested_reviewer_github_user_ids,
                           participant_github_user_ids, assignees, labels, reviews, review_decision,
                           title, owner, repo, number, author_login
                    FROM github_pull_request
                    WHERE github_key = fe.foreign_entity_id
                    OFFSET 0
                ) gpr ON true
                WHERE fe.foreign_entity_source = $10::text
                  AND EXISTS (
                    SELECT 1
                    FROM source_ids s
                    WHERE s.stored_for_id = fe.stored_for_id
                      AND s.stored_for_auth_entity = fe.stored_for_auth_entity
                )
                  AND (
                    $4::text IS NULL
                    OR jsonb_path_match(
                        jsonb_build_object(
                            'id', fe.id::text,
                            'foreignEntityId', fe.foreign_entity_id,
                            'foreignEntitySource', fe.foreign_entity_source
                        ),
                        ($4::text)::jsonpath
                    )
                  )
                  AND (
                    $11::text IS NULL
                    OR (gpr.github_key IS NOT NULL AND jsonb_path_match(
                        jsonb_build_object(
                            'repositoryId', gpr.repository_id,
                            'authorId', gpr.author_github_user_id,
                            'status', gpr.status,
                            'draft', gpr.draft,
                            'requestedReviewers', to_jsonb(gpr.requested_reviewer_github_user_ids),
                            'participants', to_jsonb(gpr.participant_github_user_ids),
                            'assignees', jsonb_path_query_array(gpr.assignees, '$[*].githubUserId'),
                            'labels', jsonb_path_query_array(gpr.labels, '$[*].name'),
                            'reviewers', jsonb_path_query_array(gpr.reviews, '$[*].reviewerGithubUserId'),
                            'reviewDecision', gpr.review_decision,
                            'reviewCount', jsonb_array_length(gpr.reviews),
                            'title', gpr.title,
                            'repository', gpr.owner || '/' || gpr.repo,
                            'number', gpr.number::text,
                            'authorLogin', gpr.author_login
                        ),
                        ($11::text)::jsonpath
                    ))
                  )
                  AND (
                    $8::int[] IS NULL
                    OR ($9::text IS NOT NULL AND (
                        SELECT COALESCE(bit_or(CASE un.state
                            WHEN 'unseen' THEN 1 WHEN 'seen' THEN 2 WHEN 'done' THEN 4 END), 0)
                        FROM user_notification un
                        WHERE un.user_id = $9::text
                          AND un.deleted_at IS NULL
                          AND un.event_item_type = 'foreign_entity'
                          AND un.event_item_id = fe.id::text
                    ) = ANY($8::int[]))
                  )
                ORDER BY
                    fe.foreign_entity_source,
                    fe.foreign_entity_id,
                    fe.id,
                    sort_at DESC,
                    fe.updated_at DESC,
                    fe.id DESC
            )
            SELECT
                id as "id!: Uuid",
                foreign_entity_id as "foreign_entity_id!: String",
                foreign_entity_source as "foreign_entity_source!: String",
                metadata as "metadata!: serde_json::Value",
                stored_for_id as "stored_for_id!: String",
                stored_for_auth_entity as "stored_for_auth_entity!: String",
                created_at as "created_at!: DateTime<Utc>",
                updated_at as "updated_at!: DateTime<Utc>"
            FROM deduped
            WHERE $5::timestamptz IS NULL
               OR ($12::bool AND (sort_at, id) > ($5::timestamptz, $6::uuid))
               OR (NOT $12::bool AND (sort_at, id) < ($5::timestamptz, $6::uuid))
            ORDER BY
                CASE WHEN $12::bool THEN sort_at END ASC,
                CASE WHEN $12::bool THEN id END ASC,
                sort_at DESC,
                id DESC
            LIMIT $7
            "#,
            source_ids,
            source_auth_entities,
            sort_method,
            filter_jsonpath,
            cursor_value,
            cursor_id,
            limit,
            notification_sets,
            notification_user_id,
            GITHUB_PULL_REQUEST_FOREIGN_ENTITY_SOURCE,
            github_pull_request_jsonpath,
            ascending,
            entity_ids,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn github_user_ids_for_macro_user(
        &self,
        macro_user_id: &str,
    ) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            SELECT github_user_id
            FROM github_links
            WHERE macro_id = $1
            "#,
            macro_user_id,
        )
        .fetch_all(&self.pool)
        .await
    }
}

impl GithubPullRequestListingRepository for PgGithubPullRequestRepo {
    type Err = sqlx::Error;

    #[tracing::instrument(
        err,
        skip(self, requesting_user, source_ids, query, github_pull_request_filter)
    )]
    async fn list_pull_requests(
        &self,
        requesting_user: Option<String>,
        source_ids: Vec<SourceId>,
        limit: u32,
        query: ForeignEntityListQuery,
        github_pull_request_filter: LiteralTree<GithubPullRequestLiteral>,
        sort_direction: GithubPullRequestSortDirection,
    ) -> Result<Vec<ForeignEntity>, Self::Err> {
        if source_ids.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }

        let entity_ids = query.filter().as_deref().and_then(exact_entity_ids);
        let HoistedForeignEntityFilters {
            includes_me,
            notification_matches,
            jsonpath: filter_jsonpath,
        } = match query
            .filter()
            .as_deref()
            .map(extract_hoisted_filters)
            .transpose()
        {
            Ok(hoisted) => hoisted.unwrap_or_default(),
            Err(UnsupportedHoistedFilter) => {
                tracing::warn!(
                    "IncludesMe or mixed metadata/notification literal under Or/Not in a foreign entity filter is unsupported; returning no results"
                );
                return Ok(Vec::new());
            }
        };

        // No possible set of notifications satisfies this boolean expression.
        // Different state literals joined by AND are not inherently contradictory.
        if notification_matches == Some(0) {
            return Ok(Vec::new());
        }

        // Match `fef: me` against every GitHub identity linked to the requesting user.
        let involves_me = if includes_me {
            let Some(requesting_user) = requesting_user.as_deref() else {
                return Ok(Vec::new());
            };
            let github_user_ids = self.github_user_ids_for_macro_user(requesting_user).await?;
            let Some(involves_me) = github_user_ids
                .into_iter()
                .map(|id| Expr::val(GithubPullRequestLiteral::Involves(id)))
                .reduce(Expr::or)
            else {
                return Ok(Vec::new());
            };
            Some(involves_me)
        } else {
            None
        };
        let github_pull_request_filter = match (github_pull_request_filter, involves_me) {
            (Some(filter), Some(involves_me)) => {
                Some(Expr::and(Arc::unwrap_or_clone(filter), involves_me))
            }
            (filter, involves_me) => filter.map(Arc::unwrap_or_clone).or(involves_me),
        };

        let notification_sets: Option<Vec<i32>> = notification_matches.map(|table| {
            (0..8)
                .filter(|present| table & (1 << present) != 0)
                .collect()
        });
        // Notification states are scoped to the requesting user's per-user notification row.
        // Without a requesting user the predicate matches nothing, so an active notification
        // filter yields no results (consistent with `fef: me` above).
        let notification_user_id = requesting_user.as_deref();

        let (source_ids, source_auth_entities) = source_id_parts(&source_ids);
        let (cursor_id, cursor_value) = query.vals();
        // Exact hydration reads few records, so it keeps the search in its jsonpath; the
        // general scan lifts it into the trigram-indexed predicate.
        let (search_pattern, github_pull_request_filter) = match github_pull_request_filter {
            Some(filter) if entity_ids.is_none() => lift_search(filter),
            filter => (None, filter),
        };
        let github_pull_request_jsonpath = github_pull_request_filter
            .as_ref()
            .map(github_pull_request_expr_jsonpath);

        let mut entities = self
            .fetch_listing(ListingQuery {
                source_ids: &source_ids,
                source_auth_entities: &source_auth_entities,
                sort_method: *query.sort_method(),
                filter_jsonpath: if entity_ids.is_some() {
                    None
                } else {
                    filter_jsonpath.as_deref()
                },
                notification_user_id,
                notification_sets: notification_sets.as_deref(),
                cursor_id: cursor_id.copied(),
                cursor_value: cursor_value.copied(),
                limit: limit as i64,
                github_pull_request_jsonpath: github_pull_request_jsonpath.as_deref(),
                search_pattern: search_pattern.as_deref(),
                ascending: sort_direction == GithubPullRequestSortDirection::Asc,
                entity_ids: entity_ids.as_deref(),
            })
            .await?;
        self.hydrate_review_metadata(&mut entities, requesting_user.as_deref())
            .await?;
        Ok(entities)
    }
}
