//! Service implementation for legacy channel list APIs.

use std::{
    collections::{HashMap, HashSet},
    str::FromStr,
};

use entity_kind::EntityType;
use frecency_core::{models::AggregateFrecency, ports::AggregateFrecencyStorage};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use uuid::Uuid;

#[cfg(test)]
mod test;

async fn get_channel_frecency<'a, Frec: AggregateFrecencyStorage>(
    service: &Frec,
    include_frecency: bool,
    user: MacroUserIdStr<'a>,
    entities: &'a [entity_kind::Entity<'a>],
) -> Result<Vec<AggregateFrecency>, Frec::Err> {
    if include_frecency {
        service
            .get_aggregate_for_user_entities(user, entities)
            .await
    } else {
        Ok(Vec::new())
    }
}

use crate::{
    models::{
        Activity, ChannelMessage, ChannelType, ChannelWithLatest, ChannelWithParticipants,
        GetChannelsByNameRequest, GetChannelsRequest, GetThreadReplyRowsRequest, NameLookup,
        ReferenceSource, ReferenceTarget, UserName, fallback_user_name,
    },
    ports::{ChannelListRepo, ChannelListService, ChannelListUserRepo},
};

/// Channel list service backed by channel, user, and frecency repositories.
pub struct ChannelListServiceImpl<Channels, Users, Frec> {
    channels: Channels,
    users: Users,
    frecency: Frec,
    agent_dms: Option<std::sync::Arc<dyn super::agent_dm::AgentDmProfiles>>,
}

impl<Channels, Users, Frec> ChannelListServiceImpl<Channels, Users, Frec>
where
    Channels: ChannelListRepo,
    Users: ChannelListUserRepo,
    Frec: AggregateFrecencyStorage,
{
    /// Create a new channel list service.
    pub fn new(channels: Channels, users: Users, frecency: Frec) -> Self {
        Self {
            channels,
            users,
            frecency,
            agent_dms: None,
        }
    }

    /// Supply batched persona presentation for private agent DMs.
    pub fn with_agent_dm_profiles(
        mut self,
        profiles: std::sync::Arc<dyn super::agent_dm::AgentDmProfiles>,
    ) -> Self {
        self.agent_dms = Some(profiles);
        self
    }
}

/// Whether a page's channel names still need resolving for the viewer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Naming {
    /// Names are stored names: resolve each for the viewer.
    Resolve,
    /// The repository already named each channel for the viewer, and a
    /// name-ordered page's next cursor is built from those names, so they are
    /// kept as read.
    Resolved,
}

impl<Channels, Users, Frec> ChannelListServiceImpl<Channels, Users, Frec>
where
    Channels: ChannelListRepo,
    Users: ChannelListUserRepo,
    Frec: AggregateFrecencyStorage,
{
    /// Add each channel's latest messages, the viewer's activity, persona and
    /// optional frecency, and resolve its name per `naming`.
    async fn enrich(
        &self,
        user: MacroUserIdStr<'static>,
        channels: Vec<ChannelWithParticipants>,
        include_frecency: bool,
        naming: Naming,
    ) -> Result<Vec<ChannelWithLatest>, rootcause::Report> {
        let channel_entities: Vec<_> = channels
            .iter()
            .map(|chan| EntityType::Channel.with_entity_string(chan.channel.id.to_string()))
            .collect();

        let channel_ids: Vec<_> = channels.iter().map(|chan| chan.channel.id).collect();
        let mut agent_profiles = match &self.agent_dms {
            Some(profiles) => {
                profiles
                    .for_channels(user.clone().into_owned(), &channel_ids)
                    .await?
            }
            None => HashMap::new(),
        };

        // Only stored names are resolved, from the other members' names.
        let participant_ids: HashSet<_> = match naming {
            Naming::Resolve => channels
                .iter()
                .flat_map(|chan| chan.participants.iter().map(|p| p.user_id.as_str()))
                .filter_map(|id| {
                    MacroUserIdStr::parse_from_str(id)
                        .ok()
                        .map(|id| id.into_owned())
                })
                .collect(),
            Naming::Resolved => HashSet::new(),
        };
        let names = async {
            if participant_ids.is_empty() {
                Ok(Vec::new())
            } else {
                self.users.get_names_for_ids(participant_ids).await
            }
        };

        let frecency = get_channel_frecency(
            &self.frecency,
            include_frecency,
            user.clone(),
            channel_entities.as_slice(),
        );

        // Each listed channel's own activity: the page was sorted and filtered
        // on it in SQL, and the cursor built from these rows must match.
        let (names, latest_messages, activities, frecency) = tokio::join!(
            names,
            self.channels
                .get_latest_channel_messages_batch(&channel_ids),
            self.channels
                .get_channel_activities(user.clone(), &channel_ids),
            frecency,
        );

        let mut activity_lookup: HashMap<Uuid, Activity> =
            activities?.into_iter().map(|a| (a.channel_id, a)).collect();

        let mut frecency_map: HashMap<Uuid, AggregateFrecency> = frecency
            .unwrap_or_default()
            .into_iter()
            .filter_map(|f| match Uuid::from_str(&f.id.entity.entity_id) {
                Ok(channel_id) => Some((channel_id, f)),
                Err(error) => {
                    tracing::warn!(
                        %error,
                        entity_id = %f.id.entity.entity_id,
                        "invalid channel entity id in frecency result"
                    );
                    None
                }
            })
            .collect();

        let name_lookup = names.map(|n| {
            n.into_iter()
                .filter_map(|n| {
                    let display = n.display_name()?;
                    Some((n.id, display))
                })
                .collect::<NameLookup>()
        })?;

        let mut latest_messages = latest_messages?;

        Ok(channels
            .into_iter()
            .map(|mut channel| {
                let agent_dm = agent_profiles.remove(&channel.channel.id);
                if naming == Naming::Resolve {
                    let resolved_name = resolve_channel_name(
                        channel.channel.channel_type,
                        channel.channel.name.as_deref(),
                        channel.channel.id,
                        user.as_ref(),
                        &channel.participants,
                        &name_lookup,
                    );
                    channel.channel.name = Some(
                        agent_dm
                            .as_ref()
                            .map(|profile| profile.name.clone())
                            .unwrap_or(resolved_name),
                    );
                }
                let activity = activity_lookup.remove(&channel.channel.id);
                let viewed_at = activity.as_ref().and_then(|a| a.viewed_at);
                let interacted_at = activity.as_ref().and_then(|a| a.interacted_at);
                let channel_id = channel.channel.id;
                ChannelWithLatest {
                    agent_dm,
                    channel,
                    latest_message: latest_messages.remove(&channel_id).unwrap_or_default(),
                    viewed_at,
                    interacted_at,
                    frecency_score: frecency_map.remove(&channel_id),
                }
            })
            .collect())
    }
}

impl<Channels, Users, Frec> ChannelListService for ChannelListServiceImpl<Channels, Users, Frec>
where
    Channels: ChannelListRepo,
    Users: ChannelListUserRepo,
    Frec: AggregateFrecencyStorage,
{
    #[tracing::instrument(err, skip_all, fields(limit = ?req.limit, include_frecency = req.include_frecency))]
    async fn get_channels(
        &self,
        req: GetChannelsRequest,
    ) -> Result<Vec<ChannelWithLatest>, rootcause::Report> {
        let include_frecency = req.include_frecency;
        let params = req.into_params();
        let user = params.user().clone();

        let channels = self
            .channels
            .get_user_channels_with_participants(params)
            .await?;

        self.enrich(user, channels, include_frecency, Naming::Resolve)
            .await
    }

    #[tracing::instrument(err, skip_all, fields(limit = req.limit, order = ?req.order, continued = req.after.is_some()))]
    async fn get_channels_by_name(
        &self,
        req: GetChannelsByNameRequest,
    ) -> Result<Vec<ChannelWithLatest>, rootcause::Report> {
        let channels = self.channels.get_user_channels_by_name(&req).await?;
        self.enrich(req.macro_id, channels, false, Naming::Resolved)
            .await
    }

    fn get_activities(
        &self,
        user: MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Activity>, rootcause::Report>> + Send {
        self.channels.get_channel_list_activities(user)
    }

    fn get_thread_messages(
        &self,
        req: GetThreadReplyRowsRequest,
    ) -> impl Future<Output = Result<Vec<ChannelMessage>, rootcause::Report>> + Send {
        self.channels.get_thread_messages(req.into_params())
    }

    fn get_reference_sources(
        &self,
        targets: &[ReferenceTarget],
    ) -> impl Future<Output = Result<Vec<ReferenceSource>, rootcause::Report>> + Send {
        self.channels.get_reference_sources(targets)
    }

    fn get_names(
        &self,
        names: std::collections::HashSet<MacroUserIdStr<'_>>,
    ) -> impl Future<Output = Result<Vec<UserName>, rootcause::Report>> + Send {
        self.users.get_names_for_ids(names)
    }
}

fn resolve_channel_name(
    channel_type: ChannelType,
    stored_name: Option<&str>,
    channel_id: Uuid,
    viewer_user_id: &str,
    participants: &[crate::models::ChannelParticipant],
    name_lookup: &NameLookup,
) -> String {
    if let Some(name) = stored_name.filter(|name| !name.is_empty()) {
        return name.to_string();
    }

    match channel_type {
        ChannelType::Public | ChannelType::Team => format!("#{}", &channel_id.to_string()[..8]),
        ChannelType::Private => {
            let mut names: Vec<_> = participants
                .iter()
                .filter(|p| p.user_id != viewer_user_id)
                .filter_map(|p| {
                    MacroUserIdStr::try_from(p.user_id.clone())
                        .ok()
                        .map(|id| id_to_display_name(&id, name_lookup))
                })
                .collect();
            names.sort();
            if names.is_empty() {
                "Private channel".to_string()
            } else {
                names.join(", ")
            }
        }
        ChannelType::DirectMessage => participants
            .iter()
            .filter(|p| p.user_id != viewer_user_id)
            .find_map(|p| {
                MacroUserIdStr::try_from(p.user_id.clone())
                    .ok()
                    .map(|id| id_to_display_name(&id, name_lookup))
            })
            .unwrap_or_else(|| "Direct message".to_string()),
    }
}

fn id_to_display_name(user_id: &MacroUserIdStr<'static>, name_lookup: &NameLookup) -> String {
    match name_lookup.get(user_id) {
        Some(name) if !name.trim().is_empty() => name.clone(),
        _ => fallback_user_name(user_id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_falls_back_to_email_local_part() {
        let name_lookup = HashMap::new();

        let user_id =
            MacroUserIdStr::try_from("macro|shepherd.hatton@gmail.com".to_string()).unwrap();

        assert_eq!(
            id_to_display_name(&user_id, &name_lookup),
            "shepherd.hatton"
        );
    }
}
