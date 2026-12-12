//! The members a viewer would not know a channel by: active people outside
//! the viewer's team and the viewer's work domain. A support channel named
//! for a teammate is found through its customer this way.

#[cfg(test)]
mod test;

use std::collections::HashSet;

use macro_user_id::{cowlike::CowLike, email::ReadEmailParts, user_id::MacroUserIdStr};

use crate::models::{ChannelType, ChannelWithParticipants, NameLookup, OutsideMember};

/// The most outside members one channel lists.
pub const OUTSIDE_MEMBER_LIMIT: usize = 20;

/// Agent teammates have addresses on this reserved domain.
const AGENT_DOMAIN_SUFFIX: &str = ".invalid";

/// The channel's outside members for `viewer`, as channel name search reads
/// them: only for a named channel the viewer is an active member of; Macro
/// users other than the viewer, not agents, not in `teammates`, and not on
/// the viewer's own work domain. A free-mail or other generic domain is never
/// a work domain, so it neither excludes members nor names one.
pub fn outside_members(
    channel: &ChannelWithParticipants,
    viewer: &MacroUserIdStr<'_>,
    teammates: &HashSet<MacroUserIdStr<'static>>,
    names: &NameLookup,
) -> Vec<OutsideMember> {
    let named = channel
        .channel
        .name
        .as_deref()
        .is_some_and(|name| !name.trim().is_empty());
    if !named
        || channel.channel.channel_type == ChannelType::DirectMessage
        || !channel.is_participant
    {
        return Vec::new();
    }
    let viewer_email = viewer.email_part();
    let own_domain = work_domain(viewer_email.domain_part());
    channel
        .participants
        .iter()
        .filter(|participant| participant.left_at.is_none())
        .filter_map(|participant| {
            MacroUserIdStr::parse_from_str(&participant.user_id)
                .ok()
                .map(|member| member.into_owned())
        })
        .filter(|member| {
            let email = member.email_part();
            !email
                .email_str()
                .eq_ignore_ascii_case(viewer_email.email_str())
                && !email
                    .domain_part()
                    .to_ascii_lowercase()
                    .ends_with(AGENT_DOMAIN_SUFFIX)
                && !teammates.contains(member)
                && !own_domain
                    .as_deref()
                    .is_some_and(|own| email.domain_part().eq_ignore_ascii_case(own))
        })
        .take(OUTSIDE_MEMBER_LIMIT)
        .map(|member| {
            let email = member.email_part();
            OutsideMember {
                name: names.get(&member).cloned(),
                email: email.email_str().to_lowercase(),
                work_domain: work_domain(email.domain_part()),
            }
        })
        .collect()
}

/// `domain`, lowercased, unless anyone can get an address on it.
fn work_domain(domain: &str) -> Option<String> {
    let domain = domain.to_ascii_lowercase();
    (!generic_email_domains::is_generic_email_domain(&domain)).then_some(domain)
}
