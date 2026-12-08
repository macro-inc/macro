use std::collections::HashSet;

use channels_core::{dm::ensure_dms_for_roster, ports::ChannelService};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use teams_core::team_repo::TeamRepository;

const PAGE_SIZE: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, strum::Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Mode {
    DryRun,
    Execute,
}

#[derive(Serialize)]
pub(crate) struct Summary {
    pub(crate) mode: Mode,
    pub(crate) teams_processed: usize,
    pub(crate) pairs_considered: usize,
    pub(crate) created: usize,
    pub(crate) existing: usize,
    pub(crate) failed: usize,
}

#[tracing::instrument(name = "teammate_dm_backfill.scan_rosters", skip_all)]
pub(crate) async fn backfill<Provider: stripe_provider::StripeTypes>(
    teams: &impl TeamRepository<Provider>,
    channels: &impl ChannelService,
    mode: Mode,
) -> anyhow::Result<Summary> {
    let mut total = Summary {
        mode,
        teams_processed: 0,
        pairs_considered: 0,
        created: 0,
        existing: 0,
        failed: 0,
    };

    let mut cursor = None;
    loop {
        let team_ids = teams
            .list_team_ids_after(cursor, PAGE_SIZE)
            .await
            .map_err(|_| anyhow::anyhow!("could not list teams"))?;
        let next_team_id = if team_ids.len() == PAGE_SIZE as usize {
            team_ids.last().copied()
        } else {
            None
        };

        for team_id in team_ids {
            total.teams_processed += 1;
            let Ok(team_with_members) = teams.get_team_by_id(&team_id).await else {
                total.failed += 1;
                tracing::error!(%team_id, "could not load team roster");
                continue;
            };
            let Ok(owner) = MacroUserIdStr::try_from(team_with_members.team.owner_id().to_string())
            else {
                total.failed += 1;
                tracing::error!(%team_id, "invalid team owner ID");
                continue;
            };
            let roster = std::iter::once(owner)
                .chain(
                    team_with_members
                        .members
                        .into_iter()
                        .map(|member| member.user_id),
                )
                .collect::<HashSet<_>>();
            let users = roster.len();
            let pairs = users.saturating_mul(users.saturating_sub(1)) / 2;
            total.pairs_considered += pairs;

            match mode {
                Mode::DryRun => tracing::info!(%team_id, pairs, "previewed team roster"),
                Mode::Execute => {
                    let Ok(summary) = channels.ensure_dms(ensure_dms_for_roster(roster)).await
                    else {
                        total.failed += 1;
                        tracing::error!(%team_id, "could not ensure teammate direct messages");
                        continue;
                    };
                    total.created += summary.created;
                    total.existing += summary.existing;
                    total.failed += summary.failed;
                    tracing::info!(
                        %team_id,
                        created = summary.created,
                        existing = summary.existing,
                        failed = summary.failed,
                        "processed team roster"
                    );
                }
            }
        }

        let Some(next_team_id) = next_team_id else {
            break;
        };
        cursor = Some(next_team_id);
    }

    Ok(total)
}
