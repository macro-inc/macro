use super::*;
use agent_attribution::{context::Attribution, scope::SessionScope};
use entity_access_core::models::{Entity, EntityPermission};
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::{
    LinkShare, channel_share_permission::UpdateChannelSharePermission,
};
use std::sync::{Arc, Mutex};

const OWNER: &str = "macro|owner@example.com";
type SavedUpdate = (
    UpdateSharePermissionRequestV2,
    Option<AuthorizedTeamShareCommand>,
);

#[derive(Clone)]
struct Repo {
    private_conversation: bool,
    on_machine: bool,
    link: LinkShareState,
    team: Option<AccessLevel>,
    id: AgentSessionId,
    writes: Arc<Mutex<Vec<SavedUpdate>>>,
}

impl Repo {
    fn new() -> Self {
        Self {
            private_conversation: false,
            on_machine: false,
            link: LinkShareState::Off,
            team: None,
            id: AgentSessionId::new(),
            writes: Default::default(),
        }
    }
}

impl SessionSharingRepo for Repo {
    async fn runs_on_machine(&self, _: AgentSessionId) -> Result<bool> {
        Ok(self.on_machine)
    }
    async fn is_private_conversation(&self, _: AgentSessionId) -> Result<bool> {
        Ok(self.private_conversation)
    }
    async fn permissions(&self, _: AgentSessionId) -> Result<SharePermissionV2> {
        let (link_share, link_share_access_level) = match self.link {
            LinkShareState::Off => (None, None),
            LinkShareState::On { scope, level } => (Some(scope), Some(level)),
        };
        Ok(SharePermissionV2 {
            id: self.id.to_string(),
            owner: OWNER.into(),
            link_share,
            link_share_access_level,
            team_share_access_level: self.team,
            channel_share_permissions: None,
        })
    }

    async fn team_share_facts(&self, _: AgentSessionId) -> Result<TeamShareFacts> {
        Ok(TeamShareFacts {
            entity: EntityType::AgentSession.with_entity_string(self.id.to_string()),
            owner: user(OWNER).into(),
            owner_team_id: Some(macro_uuid::generate_uuid_v7()),
            current: None,
            revision: 0,
        })
    }

    async fn update_permissions(
        &self,
        id: AgentSessionId,
        request: UpdateSharePermissionRequestV2,
        command: Option<AuthorizedTeamShareCommand>,
    ) -> Result<SharePermissionV2> {
        self.writes.lock().unwrap().push((request, command));
        self.permissions(id).await
    }
}

fn user(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_string()).unwrap()
}

fn entity(id: AgentSessionId, entity_type: EntityType) -> Entity {
    Entity {
        entity_type,
        entity_id: id.to_string(),
    }
}

fn owner_access(id: AgentSessionId, owner: &str) -> EntityAccessReceipt<OwnerAccessLevel> {
    EntityAccessReceipt::try_new_authenticated_user(
        user(owner),
        entity(id, EntityType::AgentSession),
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Owner,
        },
    )
    .unwrap()
}

fn request() -> UpdateSharePermissionRequestV2 {
    UpdateSharePermissionRequestV2 {
        link_share: None,
        link_share_access_level: None,
        team_share_access_level: None,
        channel_share_permissions: None,
    }
}

#[tokio::test]
async fn a_dm_owner_cannot_share_the_underlying_session() {
    let repo = Repo {
        private_conversation: true,
        ..Repo::new()
    };
    let service = SessionSharingService::new(repo.clone());
    let result = service
        .update_permissions(
            &owner_access(repo.id, OWNER),
            UpdateSharePermissionRequestV2 {
                link_share: Some(Some(LinkShare::Public)),
                link_share_access_level: Some(Some(AccessLevel::View)),
                ..request()
            },
        )
        .await;
    assert!(matches!(result, Err(AgentSessionError::InvalidSharing(_))));
    assert!(repo.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn rejects_owner_grants_before_writing() {
    let repo = Repo::new();
    let service = SessionSharingService::new(repo.clone());
    for change in [
        UpdateSharePermissionRequestV2 {
            link_share: Some(Some(LinkShare::Public)),
            link_share_access_level: Some(Some(AccessLevel::Owner)),
            ..request()
        },
        UpdateSharePermissionRequestV2 {
            channel_share_permissions: Some(vec![UpdateChannelSharePermission {
                channel_id: macro_uuid::generate_uuid_v7().to_string(),
                operation: UpdateOperation::Replace,
                access_level: Some(AccessLevel::Owner),
            }]),
            ..request()
        },
    ] {
        assert!(matches!(
            service
                .update_permissions(&owner_access(repo.id, OWNER), change)
                .await,
            Err(AgentSessionError::InvalidSharing(_))
        ));
    }
    assert!(repo.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn validates_channel_identity_and_required_access_level() {
    let repo = Repo::new();
    let service = SessionSharingService::new(repo.clone());
    for (channel_id, access_level) in [
        ("invalid".into(), Some(AccessLevel::View)),
        (macro_uuid::generate_uuid_v7().to_string(), None),
    ] {
        let change = UpdateSharePermissionRequestV2 {
            channel_share_permissions: Some(vec![UpdateChannelSharePermission {
                channel_id,
                operation: UpdateOperation::Add,
                access_level,
            }]),
            ..request()
        };
        assert!(matches!(
            service
                .update_permissions(&owner_access(repo.id, OWNER), change)
                .await,
            Err(AgentSessionError::InvalidSharing(_))
        ));
    }
    assert!(repo.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn rejects_a_receipt_for_another_entity() {
    let repo = Repo::new();
    let service = SessionSharingService::new(repo.clone());
    let access = EntityAccessReceipt::dangerously_assert_internal_user(
        &repo.id.to_string(),
        EntityType::Document,
    );
    assert!(matches!(
        service.update_permissions(&access, request()).await,
        Err(AgentSessionError::Forbidden)
    ));
    assert!(repo.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn team_sharing_requires_actual_owner_and_preserves_omission() {
    let repo = Repo::new();
    let service = SessionSharingService::new(repo.clone());
    let change = UpdateSharePermissionRequestV2 {
        team_share_access_level: Some(Some(AccessLevel::Edit)),
        ..request()
    };
    assert!(matches!(
        service
            .update_permissions(
                &owner_access(repo.id, "macro|other@example.com"),
                change.clone()
            )
            .await,
        Err(AgentSessionError::Forbidden)
    ));
    assert!(repo.writes.lock().unwrap().is_empty());
    service
        .update_permissions(&owner_access(repo.id, OWNER), change)
        .await
        .unwrap();
    service
        .update_permissions(&owner_access(repo.id, OWNER), request())
        .await
        .unwrap();
    let writes = repo.writes.lock().unwrap();
    assert_eq!(
        writes[0].1.as_ref().unwrap().target().unwrap().level,
        TeamShareLevel::Edit
    );
    assert!(writes[1].1.is_none());
}

#[tokio::test]
async fn forwards_explicit_link_and_channel_downgrades() {
    let repo = Repo::new();
    let service = SessionSharingService::new(repo.clone());
    let change = UpdateSharePermissionRequestV2 {
        link_share: Some(None),
        link_share_access_level: Some(None),
        channel_share_permissions: Some(vec![UpdateChannelSharePermission {
            channel_id: macro_uuid::generate_uuid_v7().to_string(),
            operation: UpdateOperation::Replace,
            access_level: Some(AccessLevel::View),
        }]),
        ..request()
    };
    service
        .update_permissions(&owner_access(repo.id, OWNER), change.clone())
        .await
        .unwrap();
    assert_eq!(repo.writes.lock().unwrap()[0].0, change);
}

#[tokio::test]
async fn effective_owner_access_does_not_substitute_for_the_session_owner() {
    let repo = Repo::new();
    let service = SessionSharingService::new(repo.clone());
    let public = UpdateSharePermissionRequestV2 {
        link_share: Some(Some(LinkShare::Public)),
        ..request()
    };
    for access in [
        owner_access(repo.id, "macro|other@example.com"),
        EntityAccessReceipt::dangerously_assert_internal_user(
            &repo.id.to_string(),
            EntityType::AgentSession,
        ),
    ] {
        assert!(matches!(
            service.update_permissions(&access, public.clone()).await,
            Err(AgentSessionError::Forbidden)
        ));
    }
    assert!(repo.writes.lock().unwrap().is_empty());
}

#[test]
fn a_private_agents_channel_may_watch_but_not_steer() {
    assert_eq!(
        originating_channel_access(SessionBotOwnership::User),
        AccessLevel::View
    );
}

#[test]
fn a_shared_agents_channel_may_steer() {
    assert_eq!(
        originating_channel_access(SessionBotOwnership::Shared),
        AccessLevel::Edit
    );
}

fn machine_repo() -> Repo {
    Repo {
        on_machine: true,
        ..Repo::new()
    }
}

fn link(scope: LinkShare, level: Option<AccessLevel>) -> UpdateSharePermissionRequestV2 {
    UpdateSharePermissionRequestV2 {
        link_share: Some(Some(scope)),
        link_share_access_level: Some(level),
        ..request()
    }
}

fn channel(level: AccessLevel) -> UpdateSharePermissionRequestV2 {
    UpdateSharePermissionRequestV2 {
        channel_share_permissions: Some(vec![UpdateChannelSharePermission {
            channel_id: macro_uuid::generate_uuid_v7().to_string(),
            operation: UpdateOperation::Replace,
            access_level: Some(level),
        }]),
        ..request()
    }
}

fn is_machine_refusal(result: &Result<SharePermissionV2>) -> bool {
    matches!(
        result,
        Err(AgentSessionError::InvalidSharing(message)) if *message == MACHINE_PUBLIC_LINK_MESSAGE
    )
}

#[tokio::test]
async fn a_machine_session_refuses_a_public_link_above_view() {
    let repo = machine_repo();
    let service = SessionSharingService::new(repo.clone());
    for level in [AccessLevel::Comment, AccessLevel::Edit] {
        let result = service
            .update_permissions(
                &owner_access(repo.id, OWNER),
                link(LinkShare::Public, Some(level)),
            )
            .await;
        assert!(is_machine_refusal(&result), "{level:?}: {result:?}");
    }
    assert!(repo.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_machine_session_refuses_raising_its_public_links_level() {
    let repo = Repo {
        link: LinkShareState::On {
            scope: LinkShare::Public,
            level: AccessLevel::View,
        },
        ..machine_repo()
    };
    let service = SessionSharingService::new(repo.clone());
    let result = service
        .update_permissions(
            &owner_access(repo.id, OWNER),
            UpdateSharePermissionRequestV2 {
                link_share_access_level: Some(Some(AccessLevel::Edit)),
                ..request()
            },
        )
        .await;
    assert!(is_machine_refusal(&result), "{result:?}");
    assert!(repo.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_machine_session_keeps_view_links_team_links_and_grants() {
    let repo = machine_repo();
    let service = SessionSharingService::new(repo.clone());
    for change in [
        link(LinkShare::Public, Some(AccessLevel::View)),
        link(LinkShare::Public, None),
        link(LinkShare::Team, Some(AccessLevel::Edit)),
        UpdateSharePermissionRequestV2 {
            team_share_access_level: Some(Some(AccessLevel::Edit)),
            ..request()
        },
        channel(AccessLevel::Edit),
    ] {
        service
            .update_permissions(&owner_access(repo.id, OWNER), change.clone())
            .await
            .unwrap_or_else(|error| panic!("{change:?}: {error}"));
    }
    assert_eq!(repo.writes.lock().unwrap().len(), 5);
}

#[tokio::test]
async fn an_existing_public_edit_link_is_left_as_is() {
    let repo = Repo {
        link: LinkShareState::On {
            scope: LinkShare::Public,
            level: AccessLevel::Edit,
        },
        ..machine_repo()
    };
    let service = SessionSharingService::new(repo.clone());
    for change in [
        channel(AccessLevel::View),
        // Restating the link it already has changes nothing.
        link(LinkShare::Public, Some(AccessLevel::Edit)),
        // Narrowing it is always allowed.
        link(LinkShare::Public, Some(AccessLevel::View)),
        UpdateSharePermissionRequestV2 {
            link_share: Some(None),
            ..request()
        },
    ] {
        service
            .update_permissions(&owner_access(repo.id, OWNER), change.clone())
            .await
            .unwrap_or_else(|error| panic!("{change:?}: {error}"));
    }
}

#[tokio::test]
async fn a_session_off_any_machine_may_be_shared_publicly_at_edit() {
    let repo = Repo::new();
    let service = SessionSharingService::new(repo.clone());
    service
        .update_permissions(
            &owner_access(repo.id, OWNER),
            link(LinkShare::Public, Some(AccessLevel::Edit)),
        )
        .await
        .unwrap();
    assert_eq!(repo.writes.lock().unwrap().len(), 1);
}

async fn under_scope<F: Future>(scope: SessionScope, future: F) -> F::Output {
    agent_attribution::context::scope_attribution(
        Attribution {
            scope: Some(scope),
            program: true,
            ..Attribution::default()
        },
        future,
    )
    .await
}

#[tokio::test]
async fn a_scope_that_may_not_share_changes_no_link_or_team_share() {
    let repo = Repo::new();
    let service = SessionSharingService::new(repo.clone());
    for change in [
        link(LinkShare::Public, Some(AccessLevel::View)),
        link(LinkShare::Team, None),
        UpdateSharePermissionRequestV2 {
            team_share_access_level: Some(Some(AccessLevel::View)),
            ..request()
        },
    ] {
        let result = under_scope(
            SessionScope::NoSend,
            service.update_permissions(&owner_access(repo.id, OWNER), change.clone()),
        )
        .await;
        assert!(
            matches!(result, Err(AgentSessionError::SharingRefused)),
            "{change:?}: {result:?}"
        );
    }
    assert!(repo.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_scope_that_may_not_share_may_still_restate_sharing_or_change_channels() {
    let repo = Repo {
        link: LinkShareState::On {
            scope: LinkShare::Team,
            level: AccessLevel::View,
        },
        team: Some(AccessLevel::View),
        ..Repo::new()
    };
    let service = SessionSharingService::new(repo.clone());
    for change in [
        link(LinkShare::Team, Some(AccessLevel::View)),
        UpdateSharePermissionRequestV2 {
            team_share_access_level: Some(Some(AccessLevel::View)),
            ..request()
        },
        // Channel grants are refused in storage, where existing rows are known.
        channel(AccessLevel::View),
    ] {
        under_scope(
            SessionScope::NoSend,
            service.update_permissions(&owner_access(repo.id, OWNER), change.clone()),
        )
        .await
        .unwrap_or_else(|error| panic!("{change:?}: {error}"));
    }
}

#[test]
fn machine_sessions_are_the_ones_an_operator_hosts() {
    let persona = bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xa6e17));
    assert!(runs_on_machine(persona, "macrod"));
    assert!(runs_on_machine(persona, "opencode"));
    // A slug naming no runtime fails closed.
    assert!(runs_on_machine(persona, ""));
    for hosted in ["cursor", "codex-cloud", "in-memory", "macro-inmem"] {
        assert!(!runs_on_machine(persona, hosted), "{hosted}");
    }
    // A fixed system bot's slug is deployment configuration.
    for fixed in [
        bot_id::MACRO_CODER_BOT_ID,
        bot_id::CURSOR_BOT_ID,
        bot_id::CODEX_BOT_ID,
        bot_id::MACRO_NEW_BOT_ID,
    ] {
        assert!(!runs_on_machine(fixed, "macrod"));
    }
}

#[test]
fn the_link_after_an_update_matches_what_storage_writes() {
    let public_view = LinkShareState::On {
        scope: LinkShare::Public,
        level: AccessLevel::View,
    };
    let level_only = UpdateSharePermissionRequestV2 {
        link_share_access_level: Some(Some(AccessLevel::Edit)),
        ..request()
    };
    assert_eq!(
        link_after(LinkShareState::Off, &level_only),
        LinkShareState::Off
    );
    assert_eq!(
        link_after(public_view, &level_only),
        LinkShareState::On {
            scope: LinkShare::Public,
            level: AccessLevel::Edit
        }
    );
    assert_eq!(
        link_after(LinkShareState::Off, &link(LinkShare::Public, None)),
        public_view
    );
    assert_eq!(link_after(public_view, &request()), public_view);
}
