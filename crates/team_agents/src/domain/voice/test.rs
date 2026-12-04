use std::sync::Mutex;

use entity_access::domain::models::{Entity, EntityPermission, EntityType};
use feature_flags::{FlagSnapshot, FlagValue};
use macro_user_id::cowlike::CowLike;
use rootcause::Report;

use super::*;
use crate::domain::service::AGENT_TEAMMATES_FLAG;

const ADMIN: &str = "macro|admin@example.com";
const TEAM: &str = "0193a1b2-0000-7000-8000-0000000000aa";

/// One voice, and every sample it was asked for.
#[derive(Default)]
struct Provider {
    samples: Mutex<Vec<(String, Uuid, String)>>,
}

impl VoiceProvider for Provider {
    async fn catalog(&self) -> Result<Vec<Voice>, TeamAgentError> {
        Ok(vec![Voice {
            model: VoiceModel::parse("aura-2-thalia-en").unwrap(),
            name: "Thalia".to_owned(),
            accent: "American".to_owned(),
            tags: vec!["feminine".to_owned()],
            languages: vec!["en".to_owned()],
        }])
    }

    async fn sample(
        &self,
        actor: &MacroUserIdStr<'_>,
        team: Uuid,
        model: &VoiceModel,
    ) -> Result<Vec<u8>, TeamAgentError> {
        self.samples.lock().unwrap().push((
            actor.as_ref().to_owned(),
            team,
            model.as_str().to_owned(),
        ));
        Ok(b"RIFF".to_vec())
    }
}

struct Flags(bool);

impl FeatureFlags for Flags {
    async fn load(&self, user: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, Report> {
        Ok(FlagSnapshot::new([(
            AGENT_TEAMMATES_FLAG.to_owned(),
            FlagValue::Boolean(self.0 && user.as_ref() != AGENT),
        )]))
    }
}

const AGENT: &str = "macro|ada@agents.macro.invalid";
const MEMBER: &str = "macro|member@example.com";

fn receipt_as(user: &str, role: TeamRole) -> EntityAccessReceipt<MemberTeamRole> {
    EntityAccessReceipt::try_new_authenticated_user(
        MacroUserIdStr::parse_from_str(user).unwrap().into_owned(),
        Entity {
            entity_id: TEAM.to_owned(),
            entity_type: EntityType::Team,
        },
        EntityPermission::TeamRole { role },
    )
    .unwrap()
}

fn receipt() -> EntityAccessReceipt<MemberTeamRole> {
    receipt_as(ADMIN, TeamRole::Admin)
}

/// The agent follows its creator, the admin; PostHog, like `Flags` when
/// asked for an agent, never targets an agent's own account.
struct Creators;

impl agent_credentials::AgentCreators for Creators {
    async fn creator_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MacroUserIdStr<'static>>, Report> {
        Ok((agent.as_ref() == AGENT)
            .then(|| MacroUserIdStr::parse_from_str(ADMIN).unwrap().into_owned()))
    }
}

#[tokio::test]
async fn admins_hear_only_catalog_voices_billed_to_their_team() {
    let voices = Voices::new(Provider::default(), Some(Flags(true)), Creators);

    assert_eq!(voices.catalog(receipt()).await.unwrap().len(), 1);
    assert_eq!(
        voices
            .sample(receipt(), &VoiceModel::parse("aura-2-thalia-en").unwrap())
            .await
            .unwrap(),
        b"RIFF"
    );
    assert!(matches!(
        voices
            .sample(receipt(), &VoiceModel::parse("aura-2-zeus-en").unwrap())
            .await,
        Err(TeamAgentError::UnknownVoice)
    ));
    assert_eq!(
        *voices.provider.samples.lock().unwrap(),
        [(
            ADMIN.to_owned(),
            Uuid::parse_str(TEAM).unwrap(),
            "aura-2-thalia-en".to_owned()
        )]
    );
}

#[tokio::test]
async fn voices_stay_closed_without_the_rollout() {
    for flags in [None, Some(Flags(false))] {
        let voices = Voices::new(Provider::default(), flags, Creators);

        assert!(matches!(
            voices.catalog(receipt()).await,
            Err(TeamAgentError::NotEnabled)
        ));
        assert!(matches!(
            voices
                .sample(receipt(), &VoiceModel::parse("aura-2-thalia-en").unwrap())
                .await,
            Err(TeamAgentError::NotEnabled)
        ));
        assert!(voices.provider.samples.lock().unwrap().is_empty());
    }
}

/// An agent hears the catalog's voices to choose its own, billed to its
/// team; a plain member, who picks no voice, is refused.
#[tokio::test]
async fn an_agent_discovers_voices_and_a_plain_member_does_not() {
    let voices = Voices::new(Provider::default(), Some(Flags(true)), Creators);
    let thalia = VoiceModel::parse("aura-2-thalia-en").unwrap();

    assert_eq!(
        voices
            .catalog(receipt_as(AGENT, TeamRole::Member))
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        voices
            .sample(receipt_as(AGENT, TeamRole::Member), &thalia)
            .await
            .unwrap(),
        b"RIFF"
    );
    assert!(matches!(
        voices.catalog(receipt_as(MEMBER, TeamRole::Member)).await,
        Err(TeamAgentError::NotEnabled)
    ));
    assert!(matches!(
        voices
            .sample(receipt_as(MEMBER, TeamRole::Member), &thalia)
            .await,
        Err(TeamAgentError::NotEnabled)
    ));
    assert_eq!(
        *voices.provider.samples.lock().unwrap(),
        [(
            AGENT.to_owned(),
            Uuid::parse_str(TEAM).unwrap(),
            "aura-2-thalia-en".to_owned()
        )]
    );
}
