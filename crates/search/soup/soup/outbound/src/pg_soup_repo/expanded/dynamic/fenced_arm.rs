//! A union arm that reads its rows and their filters behind an `OFFSET` fence
//! and checks access once per survivor.
//!
//! Postgres otherwise checks access first, on every row the arm starts from,
//! and pays a grant lookup for each row the arm's filters then reject. The
//! fence's two halves are private to this module: [`FencedArm::push`] writes
//! both around the arm, so neither can go out without the other.

use sqlx::{Postgres, QueryBuilder};

use super::{ExcludedSources, fenced_entity_access_exclude, timestamp_keyset};
use crate::pg_soup_repo::candidate_gates::{PER_CANDIDATE, uuid_guarded};

/// How much of a fenced arm its query reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    /// One flat timestamp page. The arm reads its rows in page order, past the
    /// cursor, so the access probes stop at the page's `LIMIT` and skip
    /// earlier pages. The outer `TopItems` keeps the same cursor predicate.
    Flat,
    /// Every row: property and name sorts, which order outside the arm, and
    /// grouped pages, which count every row.
    All,
}

/// What a fenced arm's text ids are known to hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ids {
    /// Canonical uuids, such as the ids a filter names: the probe's cast is
    /// exact.
    Uuid,
    /// Any text, such as a property row's entity id: the probe runs behind
    /// [`uuid_guarded`].
    Text,
}

/// The fence around one arm, and the access check that closes it.
#[derive(Clone, Copy, Debug)]
pub(super) struct FencedArm {
    /// The fenced subquery's alias.
    pub(super) alias: &'static str,
    /// The `entity_access.entity_type` of the arm's rows.
    pub(super) entity_type: &'static str,
    pub(super) page: Page,
    pub(super) ids: Ids,
    /// The bind slot of the caller's source ids.
    pub(super) source_ids: usize,
    pub(super) excluded: Option<ExcludedSources>,
}

impl FencedArm {
    const OPEN: &'static str = "SELECT * FROM (";

    /// Writes the arm `body` builds: as it stands, or inside `fence`.
    pub(super) fn push<'args>(
        fence: Option<Self>,
        builder: &mut QueryBuilder<'args, Postgres>,
        body: impl FnOnce(&mut QueryBuilder<'args, Postgres>),
    ) {
        let Some(fence) = fence else {
            body(builder);
            return;
        };

        builder.push(Self::OPEN);
        body(builder);
        builder.push(fence.close());
    }

    /// Ends the fenced subquery and probes `entity_access` for each row it
    /// returned.
    fn close(self) -> String {
        let Self {
            alias, entity_type, ..
        } = self;
        let id = format!("{alias}.id");

        let mut access = access_probe(&id, entity_type, self.source_ids);
        if let Some(excluded) = self.excluded {
            access.push_str(" AND ");
            access.push_str(&fenced_entity_access_exclude(
                &format!("{id}::uuid"),
                entity_type,
                excluded,
            ));
        }
        let access = match self.ids {
            Ids::Uuid => access,
            Ids::Text => uuid_guarded(&id, format!("({access})")),
        };

        match self.page {
            Page::Flat => {
                let past_cursor = timestamp_keyset(&format!("{alias}.sort_ts"), &id);
                format!(
                    " ORDER BY sort_ts DESC, id DESC {PER_CANDIDATE}) {alias} WHERE {past_cursor} AND {access}\n"
                )
            }
            Page::All => format!(" {PER_CANDIDATE}) {alias} WHERE {access}\n"),
        }
    }
}

/// The access check for one row of a fenced arm: does any grant of the bound
/// sources name it. It compares the uuid column, not `entity_id::text`, so the
/// two partial unique indexes answer it from the index alone; the text
/// expression index needs a heap read per probe. The fence keeps the cast from
/// running before the arm's filters.
fn access_probe(id_sql: &str, entity_type: &str, source_ids: usize) -> String {
    let entity_id = format!("{id_sql}::uuid");
    let probe = |project: &str| {
        format!(
            r#"EXISTS (
                    SELECT 1 FROM entity_access ea
                    WHERE ea.entity_id = {entity_id}
                        AND ea.entity_type = '{entity_type}'
                        AND ea.source_id = ANY(${source_ids}::text[])
                        AND ea.granted_from_project_id {project}
                    {PER_CANDIDATE}
                )"#
        )
    };
    format!("({} OR {})", probe("IS NULL"), probe("IS NOT NULL"))
}
