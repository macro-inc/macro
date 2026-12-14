use channels_core::service::team_support::{TeamSupportChannel, TeamSupportRepo};

use super::{CreatedChannel, MacroUserIdStr, PgChannelsRepo, Uuid, create_activity};

impl TeamSupportRepo for PgChannelsRepo {
    async fn open_team_support(
        &self,
        team_id: Uuid,
        member: &MacroUserIdStr<'_>,
        sender: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<Option<TeamSupportChannel>> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;

        // Skip repeat joins before locking. Take both team locks in stable order
        // so roster changes either precede our snapshot or see the new link.
        let teams = sqlx::query_scalar!(
            r#"
            SELECT id FROM team
            WHERE (id = $1 OR id = (SELECT team_id FROM team_user WHERE user_id = $2))
              AND NOT EXISTS (SELECT 1 FROM comms_team_support_channels WHERE team_id = $1)
            ORDER BY id FOR UPDATE
            "#,
            team_id,
            sender.as_ref(),
        )
        .fetch_all(&mut *tx)
        .await?;
        let Some(support_team) = teams.into_iter().find(|id| *id != team_id) else {
            return Ok(None);
        };

        // Recheck after any lock wait. An agent or a stale callback must not
        // trigger creation, even if the team has other human members.
        let Some(team) = sqlx::query!(
            r#"
            SELECT t.owner_id, t.name FROM team t
            JOIN team_user m ON m.team_id = t.id AND m.user_id = $2
            JOIN "User" u ON u.id = m.user_id
            WHERE t.id = $1 AND m.pending_admission_id IS NULL AND NOT u."isAgent"
              AND EXISTS (
                  SELECT 1 FROM team_user other JOIN "User" person ON person.id = other.user_id
                  WHERE other.team_id = t.id AND other.user_id <> m.user_id
                    AND other.pending_admission_id IS NULL AND NOT person."isAgent"
              )
              AND EXISTS (
                  SELECT 1 FROM team_user s JOIN team support ON support.id = s.team_id
                  WHERE s.team_id = $3 AND s.user_id = $4 AND s.pending_admission_id IS NULL
                    AND split_part(support.owner_id, '@', -1) = split_part($4, '@', -1)
              )
              AND NOT EXISTS (SELECT 1 FROM comms_team_support_channels WHERE team_id = $1)
            "#,
            team_id,
            member.as_ref(),
            support_team,
            sender.as_ref(),
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(None);
        };

        let owner = MacroUserIdStr::try_from(team.owner_id)?;
        let name = format!(
            "{} x Macro",
            team.name.chars().take(247).collect::<String>()
        );
        let id = macro_uuid::generate_uuid_v7();
        sqlx::query!(
            "INSERT INTO comms_channels (id, name, owner_id, channel_type) VALUES ($1, $2, $3, 'private')",
            id, name, owner.as_ref(),
        ).execute(&mut *tx).await?;
        sqlx::query!(
            "INSERT INTO comms_team_support_channels (channel_id, team_id, support_team_id) VALUES ($1, $2, $3)",
            id, team_id, support_team,
        ).execute(&mut *tx).await?;

        let participant_user_ids = sqlx::query_scalar!(
            r#"
            INSERT INTO comms_channel_participants (channel_id, user_id, role)
            SELECT $1, m.user_id,
                   (CASE WHEN m.user_id = $4 THEN 'owner' ELSE 'member' END)::comms_participant_role
            FROM team_user m JOIN "User" u ON u.id = m.user_id
            WHERE m.team_id IN ($2, $3) AND m.pending_admission_id IS NULL AND NOT u."isAgent"
            RETURNING user_id
            "#,
            id,
            team_id,
            support_team,
            owner.as_ref(),
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(MacroUserIdStr::try_from)
        .collect::<Result<Vec<_>, _>>()?;

        if !participant_user_ids.contains(&owner)
            || !participant_user_ids.iter().any(|id| id == sender)
        {
            return Ok(None);
        }
        create_activity(&mut *tx, id, owner.as_ref()).await?;
        tx.commit().await?;
        Ok(Some(TeamSupportChannel {
            channel: CreatedChannel {
                id,
                participant_user_ids,
            },
            name,
            owner,
        }))
    }
}
