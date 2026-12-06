use chrono_tz::Tz;

use super::*;

#[test]
fn the_wire_carries_the_zone_and_its_source_or_null() {
    let known = serde_json::to_value(OwnerTimeZone {
        time_zone: Some(ResolvedTimeZone {
            time_zone: Tz::America__New_York,
            source: TimeZoneSource::PrimaryCalendar,
        }),
    })
    .unwrap();
    assert_eq!(
        known,
        serde_json::json!({
            "timeZone": { "timeZone": "America/New_York", "source": "primaryCalendar" }
        })
    );

    let unknown = serde_json::to_value(OwnerTimeZone { time_zone: None }).unwrap();
    assert_eq!(unknown, serde_json::json!({ "timeZone": null }));
}

/// The read over MacroDB, as the auth service composes it.
#[cfg(feature = "outbound")]
mod postgres {
    use agent_credentials::rollout::PgAgentCreators;
    use calendar_events::domain::service::CalendarService;
    use calendar_events::outbound::pg::PgCalendarRepository;
    use chrono_tz::Tz;
    use entity_access::domain::models::EntityType;
    use feature_flags::{FlagSnapshot, FlagValue};
    use macro_db_migrator::MACRO_DB_MIGRATIONS;
    use macro_user_id::cowlike::CowLike;
    use rootcause::Report;
    use sqlx::PgPool;

    use super::super::*;
    use crate::domain::service::AGENT_TEAMMATES_FLAG;
    use crate::outbound::calendar_time_zones::CalendarTimeZones;
    use crate::outbound::pg_team_agents_repo::PgTeamAgentsRepo;

    const TEAM: &str = "0193a1b2-0000-7000-8000-0000000000aa";
    const OTHER_TEAM: &str = "0193a1b2-0000-7000-8000-0000000000bb";
    const KIT: &str = "macro|kit@agents.macro.invalid";
    const BO: &str = "macro|bo@agents.macro.invalid";
    const CY: &str = "macro|cy@agents.macro.invalid";
    const DEE: &str = "macro|dee@agents.macro.invalid";
    const ADA: &str = "macro|ada@example.com";
    const OLIVE: &str = "macro|olive@example.com";

    /// The fixture team's owner; the teams service reads it in the auth
    /// service.
    struct Olive;

    impl TeamOwners for Olive {
        async fn team_owner(
            &self,
            receipt: &EntityAccessReceipt<MemberTeamRole>,
        ) -> Result<MacroUserIdStr<'static>, TeamAgentError> {
            assert_eq!(receipt.entity().entity_id, TEAM);
            Ok(MacroUserIdStr::parse_from_str(OLIVE).unwrap().into_owned())
        }
    }

    struct Flags(bool);

    impl FeatureFlags for Flags {
        async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, Report> {
            Ok(FlagSnapshot::new([(
                AGENT_TEAMMATES_FLAG.to_owned(),
                FlagValue::Boolean(self.0),
            )]))
        }
    }

    type Reads = AgentOwnerTimeZones<
        PgTeamAgentsRepo,
        Olive,
        PgAgentCreators,
        Flags,
        CalendarTimeZones<CalendarService<PgCalendarRepository>>,
    >;

    fn reads(pool: &PgPool, enabled: bool) -> Reads {
        AgentOwnerTimeZones::new(
            PgTeamAgentsRepo::new(pool.clone()),
            Olive,
            PgAgentCreators::new(pool.clone()),
            Some(Flags(enabled)),
            CalendarTimeZones(CalendarService::new(PgCalendarRepository::new(
                pool.clone(),
            ))),
        )
    }

    fn receipt(user: &str, team: &str) -> EntityAccessReceipt<MemberTeamRole> {
        EntityAccessReceipt::dangerously_assert_authenticated_user(
            MacroUserIdStr::parse_from_str(user).unwrap().into_owned(),
            team,
            EntityType::Team,
        )
    }

    #[sqlx::test(fixtures("test/owner_time_zone.sql"), migrator = "MACRO_DB_MIGRATIONS")]
    async fn an_agent_reads_its_inviters_zone(pool: PgPool) {
        let zone = reads(&pool, true)
            .owner_time_zone(receipt(KIT, TEAM))
            .await
            .unwrap();

        assert_eq!(
            zone,
            OwnerTimeZone {
                time_zone: Some(ResolvedTimeZone {
                    time_zone: Tz::America__New_York,
                    source: TimeZoneSource::Setting,
                }),
            }
        );
    }

    #[sqlx::test(fixtures("test/owner_time_zone.sql"), migrator = "MACRO_DB_MIGRATIONS")]
    async fn an_agent_whose_inviter_left_or_is_gone_reads_the_team_owners_zone(pool: PgPool) {
        for agent in [DEE, BO] {
            let zone = reads(&pool, true)
                .owner_time_zone(receipt(agent, TEAM))
                .await
                .unwrap();

            assert_eq!(
                zone.time_zone.map(|zone| zone.time_zone),
                Some(Tz::Europe__Paris),
                "{agent}"
            );
        }
    }

    #[sqlx::test(fixtures("test/owner_time_zone.sql"), migrator = "MACRO_DB_MIGRATIONS")]
    async fn an_owner_without_a_zone_reads_as_none(pool: PgPool) {
        let zone = reads(&pool, true)
            .owner_time_zone(receipt(CY, TEAM))
            .await
            .unwrap();

        assert_eq!(zone, OwnerTimeZone { time_zone: None });
    }

    #[sqlx::test(fixtures("test/owner_time_zone.sql"), migrator = "MACRO_DB_MIGRATIONS")]
    async fn an_agent_with_another_teams_receipt_reads_nothing(pool: PgPool) {
        let refused = reads(&pool, true)
            .owner_time_zone(receipt(KIT, OTHER_TEAM))
            .await;

        assert!(matches!(refused, Err(TeamAgentError::NotFound)));
    }

    #[sqlx::test(fixtures("test/owner_time_zone.sql"), migrator = "MACRO_DB_MIGRATIONS")]
    async fn a_person_is_not_an_agent(pool: PgPool) {
        let refused = reads(&pool, true).owner_time_zone(receipt(ADA, TEAM)).await;

        assert!(matches!(refused, Err(TeamAgentError::NotFound)));
    }

    #[sqlx::test(fixtures("test/owner_time_zone.sql"), migrator = "MACRO_DB_MIGRATIONS")]
    async fn nothing_is_read_outside_the_creators_rollout(pool: PgPool) {
        let refused = reads(&pool, false)
            .owner_time_zone(receipt(KIT, TEAM))
            .await;

        assert!(matches!(refused, Err(TeamAgentError::NotEnabled)));
    }
}
