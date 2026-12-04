use std::sync::{Arc, Mutex};

use channels::domain::{
    models::{
        AttachmentEntityReference, ChannelAttachmentType, ChannelParticipant, CreateChannelResponse,
    },
    ports::{ChannelAttachmentsPage, ChannelMessagesErr, ChannelMutationErr, ChannelPictureAccess},
};
use models_pagination::{CreatedAt, Query};

use super::*;

const CUSTOMER_TEAM: Uuid = Uuid::from_u128(0xc0);
const MACRO_TEAM: Uuid = Uuid::from_u128(0xac);
const CHANNEL_ID: Uuid = Uuid::from_u128(0xcc);

#[derive(Clone, Default)]
struct RecordingChannels {
    created: Arc<Mutex<Vec<(MacroUserIdStr<'static>, CreateConnectedTeamsChannelRequest)>>>,
}

impl ChannelService for RecordingChannels {
    async fn set_channel_picture(
        &self,
        _access: ChannelPictureAccess,
        _picture_id: Option<Uuid>,
    ) -> Result<(), ChannelMutationErr> {
        unimplemented!("not used by the team support channel")
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: Uuid,
        _query: Query<Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        unimplemented!("not used by the team support channel")
    }

    async fn get_channel_participants(
        &self,
        _channel_id: Uuid,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        unimplemented!("not used by the team support channel")
    }

    async fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> Result<Vec<AttachmentEntityReference>, ChannelMessagesErr> {
        unimplemented!("not used by the team support channel")
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        unimplemented!("not used by the team support channel")
    }

    async fn create_connected_teams_channel(
        &self,
        owner: MacroUserIdStr<'static>,
        req: CreateConnectedTeamsChannelRequest,
    ) -> Result<CreateChannelResponse, ChannelMutationErr> {
        self.created.lock().unwrap().push((owner, req));
        Ok(CreateChannelResponse {
            id: CHANNEL_ID.to_string(),
        })
    }
}

struct FixedTeam(Option<Uuid>);

impl SupportTeamLookup for FixedTeam {
    async fn team_of(&self, user: &MacroUserIdStr<'_>) -> Result<Option<Uuid>, Report> {
        assert_eq!(user.as_ref(), "macro|julia@macro.com");
        Ok(self.0)
    }
}

#[derive(Clone, Default)]
struct RecordingGateway {
    posted: Arc<Mutex<Vec<(Sender, Uuid, PostMessage)>>>,
}

impl SupportChannelMessageGateway for RecordingGateway {
    async fn post_message(
        &self,
        actor: Sender,
        channel_id: Uuid,
        request: PostMessage,
    ) -> Result<(), Report> {
        self.posted
            .lock()
            .unwrap()
            .push((actor, channel_id, request));
        Ok(())
    }
}

fn user_id(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).unwrap()
}

fn new_team(team_id: Uuid) -> NewTeam {
    NewTeam {
        team_id,
        name: "Acme".to_string(),
        owner: user_id("owner@example.com"),
    }
}

const EXPECTED_WELCOME: &str = concat!(
    "Hey <m-user-mention>{\"userId\":\"macro|owner@example.com\",\"email\":\"owner@example.com\"}</m-user-mention>,\n",
    "\n",
    "thanks for creating a team on Macro!\n",
    "\n",
    "in addition to your individual support channels, this is your team channel with our engineering, sales and support folks.\n",
    "\n",
    "feel free to ask us about pricing plans, submit feature requests here, report bugs, or just tell us what's working and what's confusing as you're getting set up.\n",
    "\n",
    "we're happy to help and will quickly iterate on your feedback.",
);

#[tokio::test]
async fn a_new_team_gets_a_channel_with_macro_and_a_welcome_from_the_support_sender() {
    let channels = RecordingChannels::default();
    let gateway = RecordingGateway::default();
    let support = TeamSupportChannel::new(
        channels.clone(),
        FixedTeam(Some(MACRO_TEAM)),
        gateway.clone(),
    );

    support.welcome(new_team(CUSTOMER_TEAM)).await.unwrap();

    assert_eq!(
        *channels.created.lock().unwrap(),
        vec![(
            user_id("owner@example.com"),
            CreateConnectedTeamsChannelRequest {
                name: "Acme x Macro".to_string(),
                team_ids: BTreeSet::from([CUSTOMER_TEAM, MACRO_TEAM]),
            },
        )]
    );
    let posted = gateway.posted.lock().unwrap();
    let [(actor, channel_id, welcome)] = posted.as_slice() else {
        panic!("expected exactly one posted message, got {}", posted.len());
    };
    assert_eq!(actor.as_user(), Some(&user_id("julia@macro.com")));
    assert_eq!(*channel_id, CHANNEL_ID);
    assert_eq!(welcome.content, EXPECTED_WELCOME);
    assert_eq!(
        welcome.mentions,
        vec![SimpleMention::user(&user_id("owner@example.com"))]
    );
    assert_eq!(
        welcome.notification_policy,
        PostMessageNotificationPolicy::MentionsOnly
    );
    assert_eq!(welcome.thread_id, None);
}

#[tokio::test]
async fn macros_own_team_gets_no_support_channel() {
    let channels = RecordingChannels::default();
    let gateway = RecordingGateway::default();
    let support = TeamSupportChannel::new(
        channels.clone(),
        FixedTeam(Some(MACRO_TEAM)),
        gateway.clone(),
    );

    support.welcome(new_team(MACRO_TEAM)).await.unwrap();

    assert!(channels.created.lock().unwrap().is_empty());
    assert!(gateway.posted.lock().unwrap().is_empty());
}

#[tokio::test]
async fn without_a_macro_team_no_support_channel_is_opened() {
    let channels = RecordingChannels::default();
    let gateway = RecordingGateway::default();
    let support = TeamSupportChannel::new(channels.clone(), FixedTeam(None), gateway.clone());

    support.welcome(new_team(CUSTOMER_TEAM)).await.unwrap();

    assert!(channels.created.lock().unwrap().is_empty());
    assert!(gateway.posted.lock().unwrap().is_empty());
}
