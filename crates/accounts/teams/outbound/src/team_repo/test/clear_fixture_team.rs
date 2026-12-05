//! A real empty-ownership proof for repository-only deletion fixtures.
//!
//! The fixtures supply their original bot roster, including grant-only bot ids.
//! Registry reads use the same Postgres adapter as production and include trash.
//! Existing fixture entities are never purged: any owned entity fails setup.

use bot_id::BotId;
use teams_core::owned_entity_cleanup::{
    ClearedTeam, OwnedEntityCleanup, OwnedEntityRef, TeamDeletionGuard, TeamDeletionOwner,
    clear_team,
};
use uuid::Uuid;
use {
    entity_registry_core::EntityRegistryService, entity_registry_core::EntityRegistryServiceImpl,
    entity_registry_outbound::pg_entity_registry_repo::PgEntityRegistryRepository,
};

#[derive(Clone)]
struct RepositoryFixtureCleanup {
    registry: EntityRegistryServiceImpl<PgEntityRegistryRepository>,
    team_id: Uuid,
    bot_ids: Vec<BotId>,
}

impl OwnedEntityCleanup for RepositoryFixtureCleanup {
    type Err = std::io::Error;

    async fn prepare_team_deletion(
        &self,
        team_id: Uuid,
    ) -> Result<Option<Box<dyn TeamDeletionGuard>>, Self::Err> {
        if team_id != self.team_id {
            return Err(std::io::Error::other("unexpected fixture team"));
        }
        Ok(None)
    }

    async fn team_bots(&self, team_id: Uuid) -> Result<Vec<BotId>, Self::Err> {
        if team_id != self.team_id {
            return Err(std::io::Error::other("unexpected fixture team"));
        }
        Ok(self.bot_ids.clone())
    }

    async fn owned_by(&self, owner: &TeamDeletionOwner) -> Result<Vec<OwnedEntityRef>, Self::Err> {
        self.registry
            .list_all_owned_by(&owner.as_owner())
            .await
            .map_err(|error| std::io::Error::other(error.to_string()))
            .map(|records| {
                records
                    .into_iter()
                    .map(|record| OwnedEntityRef {
                        id: record.id,
                        entity_type: record.entity_type,
                        owner: *owner,
                    })
                    .collect()
            })
    }

    async fn purge(&self, _entity: &OwnedEntityRef) -> Result<(), Self::Err> {
        Err(std::io::Error::other(
            "repository fixture unexpectedly owns content",
        ))
    }

    async fn release_computers(&self, _team_id: Uuid) -> Result<(), Self::Err> {
        Err(std::io::Error::other(
            "repository fixture cannot release computers",
        ))
    }
}

pub(super) async fn cleared_fixture_team(
    pool: &sqlx::PgPool,
    team_id: Uuid,
    bot_ids: Vec<BotId>,
) -> Result<ClearedTeam, teams_core::owned_entity_cleanup::OwnedEntityCleanupError> {
    clear_team(
        &RepositoryFixtureCleanup {
            registry: EntityRegistryServiceImpl::new(PgEntityRegistryRepository::new(pool.clone())),
            team_id,
            bot_ids,
        },
        team_id,
    )
    .await
}
