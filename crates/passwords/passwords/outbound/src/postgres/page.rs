//! Paged metadata reads: name order without a search, the search ranking with
//! one, each row carrying its keyset position. Names and URLs only, never values.
use super::*;

/// Row fields every page query selects, before decoding.
type Row = (
    serde_json::Value,
    String,
    serde_json::Value,
    bool,
    i64,
    Option<Uuid>,
    Option<serde_json::Value>,
);

impl PgRepository {
    #[tracing::instrument(skip_all, err, name = "passwords.list.page.query", fields(team_id = %team.0, searched = !query.search.is_empty(), rows = tracing::field::Empty))]
    pub(super) async fn list_page(
        &self,
        actor: &Actor,
        team: TeamId,
        query: &PageQuery,
    ) -> Result<Vec<RankedRecord>, Error> {
        let user_grant = serde_json::json!([{"kind":"user","id":actor.user_id.as_ref()}]);
        let team_grant = serde_json::json!([{"kind":"team","id":team.0.to_string()}]);
        let kinds = query
            .kinds
            .iter()
            .map(|kind| match serde_json::to_value(kind) {
                Ok(serde_json::Value::String(kind)) => Ok(kind),
                _ => Err(Error::Invalid),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let folders = query
            .folders
            .as_ref()
            .map(|folders| folders.iter().map(Uuid::to_string).collect::<Vec<_>>());
        let limit = i64::from(query.limit);
        let mut transaction = self.bounded_transaction().await?;
        let creators = super::managed_creators(&mut transaction, actor, team).await?;
        let rows: Vec<(Row, ItemCursor)> = if query.search.is_empty() {
            let (after_name, after_id) = match &query.cursor {
                None => (None, None),
                Some(ItemCursor::Name { name, id }) => (Some(name.as_str()), Some(*id)),
                Some(ItemCursor::Search { .. }) => return Err(Error::Invalid),
            };
            // Name order through the team's name index; a page resumes after
            // the previous page's last (name, id).
            sqlx::query!(
                r#"SELECT item.id, item.metadata, item.user_id, item.grants, item.deleting, item.revision, item.totp_key_id, item.credential_use,
                          lower(item.metadata->>'name') AS "sort_name!"
                   FROM password_item_entities item
                   WHERE item.team_id=$1 AND item.deleted_at IS NULL AND NOT item.deleting
                     AND EXISTS(SELECT 1 FROM team_user membership JOIN "User" profile ON profile.id=membership.user_id WHERE membership.team_id=$1 AND membership.user_id=$2 AND NOT profile."isAgent")
                     AND (item.user_id=ANY($12) OR (NOT $5 AND (item.grants @> $3 OR item.grants @> $4)) OR EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$2 AND team_role IN ('owner','admin')))
                     AND (cardinality($6::text[])=0 OR item.metadata->>'kind'=ANY($6))
                     AND ($7::text[] IS NULL OR item.metadata->>'folderId'=ANY($7))
                     AND (NOT $8 OR EXISTS(SELECT 1 FROM password_item_favorites favorite WHERE favorite.team_id=$1 AND favorite.user_id=$2 AND favorite.item_id=item.id))
                     AND ($9::text IS NULL OR (lower(item.metadata->>'name'), item.id) > ($9, $10::uuid))
                   ORDER BY lower(item.metadata->>'name'), item.id
                   LIMIT $11"#,
                team.0,
                actor.user_id.as_ref(),
                user_grant,
                team_grant,
                query.managed_only,
                &kinds,
                folders.as_deref(),
                query.favorites_only,
                after_name,
                after_id,
                limit,
                &creators
            )
            .fetch_all(&mut *transaction)
            .await
            .map_err(database_error)?
            .into_iter()
            .map(|row| {
                (
                    (row.metadata, row.user_id, row.grants, row.deleting, row.revision, row.totp_key_id, row.credential_use),
                    ItemCursor::Name { name: row.sort_name, id: row.id },
                )
            })
            .collect()
        } else {
            let (after_contains, after_likeness, after_closeness, after_id) = match &query.cursor {
                None => (None, None, None, None),
                Some(ItemCursor::Search {
                    search,
                    contains,
                    likeness,
                    closeness,
                    id,
                }) if *search == query.search => (
                    Some(*contains),
                    Some(*likeness),
                    Some(*closeness),
                    Some(*id),
                ),
                Some(_) => return Err(Error::Invalid),
            };
            let pattern = format!(
                "%{}%",
                query
                    .search
                    .replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_")
            );
            super::resemblance_threshold(&mut transaction).await?;
            // The vault's search ranking (contains, then resembles, then
            // closeness, then newest) through the team's trigram index on name
            // and URL. A page resumes after the rank the cursor carries, so the
            // item that ended the last page may change or go without moving it.
            sqlx::query!(
                r#"WITH matched AS (
                     SELECT item.id, item.metadata, item.user_id, item.grants, item.deleting, item.revision, item.totp_key_id, item.credential_use,
                            (lower(item.metadata->>'name') || ' ' || lower(COALESCE(item.metadata->>'url',''))) LIKE $9 ESCAPE '\' AS contains,
                            word_similarity($10, lower(item.metadata->>'name') || ' ' || lower(COALESCE(item.metadata->>'url',''))) AS likeness,
                            similarity($10, lower(item.metadata->>'name') || ' ' || lower(COALESCE(item.metadata->>'url',''))) AS closeness
                     FROM password_item_entities item
                     WHERE item.team_id=$1 AND item.deleted_at IS NULL AND NOT item.deleting
                       AND EXISTS(SELECT 1 FROM team_user membership JOIN "User" profile ON profile.id=membership.user_id WHERE membership.team_id=$1 AND membership.user_id=$2 AND NOT profile."isAgent")
                       AND (item.user_id=ANY($16) OR (NOT $5 AND (item.grants @> $3 OR item.grants @> $4)) OR EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$2 AND team_role IN ('owner','admin')))
                       AND (cardinality($6::text[])=0 OR item.metadata->>'kind'=ANY($6))
                       AND ($7::text[] IS NULL OR item.metadata->>'folderId'=ANY($7))
                       AND (NOT $8 OR EXISTS(SELECT 1 FROM password_item_favorites favorite WHERE favorite.team_id=$1 AND favorite.user_id=$2 AND favorite.item_id=item.id))
                       AND ((lower(item.metadata->>'name') || ' ' || lower(COALESCE(item.metadata->>'url',''))) LIKE $9 ESCAPE '\' OR $10 <% (lower(item.metadata->>'name') || ' ' || lower(COALESCE(item.metadata->>'url',''))))
                   )
                   SELECT id, metadata, user_id, grants, deleting, revision, totp_key_id, credential_use,
                          contains AS "contains!", likeness AS "likeness!", closeness AS "closeness!"
                   FROM matched
                   WHERE $11::bool IS NULL OR (contains, likeness, closeness, id) < ($11, $12::real, $13::real, $14::uuid)
                   ORDER BY contains DESC, likeness DESC, closeness DESC, id DESC
                   LIMIT $15"#,
                team.0,
                actor.user_id.as_ref(),
                user_grant,
                team_grant,
                query.managed_only,
                &kinds,
                folders.as_deref(),
                query.favorites_only,
                pattern,
                query.search,
                after_contains,
                after_likeness,
                after_closeness,
                after_id,
                limit,
                &creators
            )
            .fetch_all(&mut *transaction)
            .await
            .map_err(database_error)?
            .into_iter()
            .map(|row| {
                (
                    (row.metadata, row.user_id, row.grants, row.deleting, row.revision, row.totp_key_id, row.credential_use),
                    ItemCursor::Search {
                        search: query.search.clone(),
                        contains: row.contains,
                        likeness: row.likeness,
                        closeness: row.closeness,
                        id: row.id,
                    },
                )
            })
            .collect()
        };
        transaction.commit().await.map_err(database_error)?;
        tracing::Span::current().record("rows", rows.len());
        rows.into_iter()
            .map(
                |(
                    (metadata, user_id, grants, deleting, revision, totp_key_id, credential_use),
                    position,
                )| {
                    Ok(RankedRecord {
                        record: decode(
                            metadata,
                            user_id,
                            grants,
                            deleting,
                            revision,
                            totp_key_id,
                            credential_use,
                        )?,
                        position,
                    })
                },
            )
            .collect()
    }
}

#[cfg(test)]
mod test;
