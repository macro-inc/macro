//! What a hidden session's code may do, decided where its credential is
//! minted and enforced wherever the credential is accepted: every service
//! that validates attribution refuses a request outside the scope.

#[cfg(test)]
mod test;

/// A narrower scope than the person's own access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionScope {
    /// A hidden suggestion generation session: it reads, writes suggestions and
    /// routine suggestions through its own tools, and drafts email; nothing
    /// else.
    Generation,
    /// A background run whose suggestion sends and posts nothing: it may change
    /// the person's own items, but nothing that reaches anyone else.
    NoSend,
    /// A routine step's dry run (a rewrite's check before it is saved): it
    /// reads and changes nothing, so code written to get past the dry run
    /// inside its process still can't write.
    DryRun,
    /// An artifact's page used by someone with "Can view": it reads, as a dry
    /// run does, and changes nothing. A name of its own, so a later change for
    /// artifacts leaves dry runs alone.
    ArtifactView,
    /// An artifact's page used by someone with "Can use" or above: it changes
    /// the person's own items as a run that sends nothing does, but reaches
    /// nobody and deletes nothing for good. A name of its own, so a later
    /// change for artifacts leaves background runs alone.
    ArtifactUse,
}

/// The scope an artifact's credential signs, from the viewer's level on the
/// artifact. Only these two are ever issued for a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ArtifactScope {
    /// "Can view": [`SessionScope::ArtifactView`].
    #[serde(rename = "artifact_view")]
    View,
    /// "Can use", "Can edit" or Owner: [`SessionScope::ArtifactUse`].
    #[serde(rename = "artifact_use")]
    Use,
}

impl ArtifactScope {
    /// The session scope it signs.
    pub fn session_scope(self) -> SessionScope {
        match self {
            Self::View => SessionScope::ArtifactView,
            Self::Use => SessionScope::ArtifactUse,
        }
    }
}

/// Requests that reach someone else: sending or scheduling mail, invites
/// and calendar changes guests hear of, posts, reactions, mentions, shares,
/// channel and call membership, team and booking settings, routines (which
/// act later), connected apps and their tools, webhooks, pings, and fetching
/// or searching the web, whose request carries what it's given out. Also the
/// requests that start work with the person's full access: a new or warmed
/// agent session, a session's control, queued prompts and app connections
/// (which resume it), its tool approvals and review decisions, running or
/// rewriting a chat's tool call (a chat message's tools are refused by its
/// route), agents, bots and the computers they run on, which act later, their
/// credentials and their screens. A run that sends nothing makes none of them.
const SENDS: &[(&str, &str)] = &[
    ("POST", "/email/messages"),
    ("POST", "/email/send-confirmed"),
    ("PUT", "/email/drafts/scheduled/{id}"),
    ("POST", "/email/drafts/{id}/transfer"),
    ("POST", "/email/calendar-events/{id}/forward"),
    ("POST", "/email/fusionauth_resend"),
    ("POST", "/email/agent-mailbox/messages"),
    ("POST", "/email/agent-mailbox/messages/{id}/reply"),
    // A snapshot makes private mailbox content readable by channel participants.
    ("POST", "/email/agent-mailbox/me/snapshots"),
    // Setup authenticates to supplied mail servers; discovery sends the address
    // to remote autoconfiguration services, even though neither submits mail.
    ("POST", "/email/links/imap"),
    ("POST", "/email/links/imap/discover"),
    ("POST", "/calendar/events/create-confirmed"),
    ("POST", "/events"),
    ("PATCH", "/events/{id}"),
    ("DELETE", "/events/{id}"),
    ("POST", "/events/{id}/copy"),
    ("POST", "/events/{id}/guests"),
    ("PUT", "/events/{id}/rsvp"),
    ("POST", "/events/{id}/replacement"),
    ("POST", "/replacements/{id}/confirm"),
    ("PUT", "/join-requests/{id}"),
    ("POST", "/calendar-events/{id}/join-requests"),
    ("POST", "/scheduling/bookings/{id}/change"),
    ("POST", "/scheduling/bookings/{id}/approve"),
    ("POST", "/scheduling/bookings/{id}/attendance"),
    ("POST", "/scheduling/bookings/{id}/cancel"),
    ("POST", "/scheduling/public/{id}/{id}/book"),
    ("POST", "/scheduling/public/bookings/{id}/cancel"),
    ("POST", "/scheduling/public/bookings/{id}/reschedule"),
    ("POST", "/scheduling/links"),
    ("PUT", "/team-sharing"),
    ("POST", "/messages/{type}/{id}"),
    ("PATCH", "/messages/{type}/{id}/items/{id}"),
    ("POST", "/messages/{type}/{id}/items/{id}/reactions"),
    ("PATCH", "/messages/{type}/{id}/threads/{id}"),
    ("POST", "/messages/{type}/{id}/typing"),
    ("POST", "/channels"),
    ("POST", "/channels/activity"),
    ("POST", "/channels/get_or_create_dm"),
    ("POST", "/channels/get_or_create_private"),
    ("POST", "/channels/mentions"),
    ("POST", "/channels/{id}/shares"),
    ("POST", "/channels/{id}/participants"),
    ("POST", "/channels/{id}/bots"),
    ("POST", "/channels/{id}/bots/scoped"),
    ("POST", "/channels/{id}/webhook"),
    ("PUT", "/channels/{id}/access-requests/mine"),
    ("POST", "/channels/{id}/access-requests/{id}/resolve"),
    ("POST", "/external-chats"),
    ("POST", "/external-chats/{id}/sends"),
    ("POST", "/external-chats/{id}/delivery"),
    ("POST", "/external-chats/{id}/messages/attachments"),
    ("POST", "/user_notifications/send"),
    ("POST", "/agent-sessions"),
    ("POST", "/agent-sessions/warm"),
    ("POST", "/agent-sessions/{id}/app-connections"),
    ("POST", "/agent-sessions/{id}/control"),
    ("PUT", "/agent-sessions/{id}/queue/{id}"),
    ("POST", "/agent-sessions/{id}/queue/{id}/steer"),
    ("POST", "/agent-sessions/{id}/tool-approvals/{id}"),
    ("POST", "/agent-sessions/{id}/reviews/{id}"),
    ("PATCH", "/agent-sessions/{id}/permissions"),
    ("PUT", "/agent-permissions/agents/{id}/policy"),
    ("PUT", "/agent-permissions/policies/{id}/entries"),
    ("POST", "/chats/{id}/tool/call"),
    ("POST", "/chats/{id}/tool/update"),
    ("POST", "/chats/{id}/tool/response/update"),
    ("POST", "/agents"),
    ("PUT", "/agents/{id}"),
    ("PATCH", "/agents/{id}"),
    ("PUT", "/agents/{id}/api-key"),
    ("DELETE", "/agents/{id}/api-key"),
    ("POST", "/bots"),
    ("PATCH", "/bots/{id}"),
    ("DELETE", "/bots/{id}"),
    ("POST", "/bots/{id}/tokens"),
    ("DELETE", "/bots/{id}/tokens/{id}"),
    ("POST", "/harness-pairings/{id}/approve"),
    ("PATCH", "/harnesses/{id}"),
    ("DELETE", "/harnesses/{id}"),
    ("PUT", "/harnesses/{id}/team-access"),
    ("POST", "/harnesses/{id}/claude-sign-in"),
    ("POST", "/harnesses/{id}/claude-sign-in/complete"),
    ("POST", "/harnesses/{id}/claude-sign-out"),
    // A screen ticket is a person's, to watch or drive in their browser.
    ("POST", "/computers/{id}/screen/tickets"),
    ("PATCH", "/external-chats/{id}/permissions"),
    ("PATCH", "/crm/pipelines/{id}/permissions"),
    ("PATCH", "/databases/{id}/permissions"),
    ("PATCH", "/forms/{id}/permissions"),
    ("PUT", "/entities/{type}/{id}/direct-access/{id}"),
    ("DELETE", "/entities/{type}/{id}/direct-access/{id}"),
    ("PUT", "/entities/{type}/{id}/access-requests/mine"),
    ("POST", "/entities/{type}/{id}/access-requests/{id}/resolve"),
    ("POST", "/agent-conversations/{id}/{id}/start-fresh"),
    ("POST", "/agent-conversations/{id}/{id}/turns/{id}/retry"),
    (
        "POST",
        "/agent-sessions/{id}/code-executions/{id}/connected-apps/{id}/{id}/calls",
    ),
    (
        "POST",
        "/agent-sessions/{id}/code-executions/{id}/connected-apps/servers",
    ),
    // An agent teammate's own app calls.
    ("POST", "/teammates/me/connected-apps/{id}/{id}/calls"),
    // A server added to a teammate's connections, which it then calls.
    ("POST", "/teammates/{id}/connectors"),
    ("POST", "/call/{id}"),
    ("POST", "/call/meetings"),
    ("PATCH", "/call/meetings/{id}"),
    ("POST", "/call/meetings/invite/{id}"),
    ("POST", "/call/meetings/invite/{id}/users"),
    ("POST", "/call/record/{id}/link"),
    ("POST", "/call/record/{id}/share-with-team/toggle"),
    // Resuming captures a live call again and can announce recording to participants.
    ("POST", "/call/record/{id}/recording/resume"),
    ("POST", "/call/guest-chat/{id}"),
    ("POST", "/call/guest-chat/{id}/messages"),
    ("PATCH", "/call/guest-chat/{id}/messages/{id}"),
    ("POST", "/call/guest-chat/{id}/messages/{id}/reactions"),
    ("POST", "/documents/{id}/comments/text"),
    ("PUT", "/documents/{id}/team_share"),
    ("PUT", "/crm/pipelines/{id}/sharing"),
    ("PUT", "/passwords/teams/{id}/items/{id}/share"),
    (
        "POST",
        "/passwords/agent/teams/{id}/items/{id}/access-requests",
    ),
    (
        "POST",
        "/passwords/teams/{id}/items/{id}/agent-access-requests/{id}/resolve",
    ),
    (
        "POST",
        "/passwords/teams/{id}/items/{id}/agents/{id}/revoke",
    ),
    ("PUT", "/databases/{id}/awareness"),
    ("POST", "/databases/{id}/webhooks"),
    ("POST", "/webhook/webhooks"),
    ("POST", "/webhook/webhooks/{id}/validate"),
    ("POST", "/web/fetch"),
    ("POST", "/web/search"),
    ("POST", "/team/invite"),
    ("POST", "/team/invite-link"),
    ("POST", "/team/domain-notice"),
    ("POST", "/referral/send"),
    ("POST", "/mobile-welcome-email"),
    ("POST", "/gtm-invite/links"),
    ("POST", "/scheduled-actions"),
    ("POST", "/scheduled-actions/spawn"),
    ("PUT", "/scheduled-actions/{id}"),
    ("PUT", "/scheduled-actions/{id}/enabled"),
    ("POST", "/scheduled-actions/{id}/execute"),
    ("PUT", "/scheduled-actions/{id}/template"),
    ("POST", "/scheduled-actions/{id}/template/activate"),
    ("POST", "/call/record/{id}/decline"),
    ("POST", "/call/ring-status/{id}/decline"),
    ("POST", "/call/record/{id}/join"),
    ("POST", "/call/record/{id}/leave"),
    ("DELETE", "/call/{id}"),
    ("DELETE", "/call/meetings/{id}"),
    ("POST", "/call/join/{id}"),
    ("POST", "/call/join/{id}/leave"),
    ("POST", "/call/meetings/join/{id}"),
    ("POST", "/call/{id}/transcript"),
    ("POST", "/channels/{id}/join"),
    ("POST", "/channels/join/{id}"),
    ("POST", "/channels/{id}/leave"),
    ("DELETE", "/channels/{id}/participants"),
    ("PATCH", "/channels/{id}"),
    ("DELETE", "/channels/{id}"),
    ("PUT", "/channels/{id}/profile_picture"),
    ("POST", "/databases/webhooks/{id}"),
    ("PUT", "/crm/email-privacy"),
    ("PUT", "/crm/email-privacy/policy"),
    ("POST", "/team/auto-join-domain/toggle"),
    ("PUT", "/scheduling/links/{id}"),
    ("PUT", "/scheduling/settings"),
    ("POST", "/github_pull_requests/draft"),
    ("POST", "/mcp/servers"),
];

/// Deletes that can't be undone in Macro: purging an item from the trash, and
/// deleting what a person keeps that has no trash to restore it from (files,
/// initiatives, call records, collaborative surfaces, agent sessions,
/// routines, passwords and their one-time codes, property definitions, saved
/// views, task and project templates, time entries and planned sessions,
/// drafts, messages, external chats,
/// connected inboxes, stored API keys and Codex sign-ins, the team's CRM
/// stages, the account, the team and its agents), removing a mailbox's CRM
/// records, which the CRM Trash purges and which can stop the mailbox sharing
/// and tell its owner, deleting CRM records, which the CRM Trash purges and
/// which can block a domain's mail for the whole team, and disconnecting a
/// connector, which revokes
/// the provider's grant to the account. A page at "Can use" may
/// move things to the trash but never makes these. Paths as the SDK sends
/// them; the harness test `an_artifact_page_deletes_nothing_for_good` holds
/// the list to the SDK's catalog.
const PERMANENT_DELETES: &[(&str, &str)] = &[
    ("DELETE", "/documents/{id}/permanent"),
    ("DELETE", "/projects/{id}/permanent"),
    ("DELETE", "/chat/{id}/permanent"),
    ("DELETE", "/api/file/{id}"),
    ("POST", "/api/file/bulk-delete"),
    ("DELETE", "/initiatives/{id}"),
    ("DELETE", "/call/record/{id}"),
    ("DELETE", "/collab_surfaces/{id}"),
    ("DELETE", "/agent-sessions/{id}"),
    ("DELETE", "/scheduled-actions/{id}"),
    ("DELETE", "/passwords/teams/{id}/items/{id}"),
    ("DELETE", "/passwords/teams/{id}/folders/{id}"),
    ("DELETE", "/passwords/teams/{id}/items/{id}/totp"),
    ("DELETE", "/cursor-api-key"),
    ("DELETE", "/codex"),
    ("DELETE", "/crm/stages"),
    ("POST", "/crm/mailbox-removals"),
    ("POST", "/crm/record-deletions"),
    ("DELETE", "/connectors/{kind}/{id}"),
    ("DELETE", "/properties/definitions/{id}"),
    ("DELETE", "/properties/definitions/{id}/options/{id}"),
    ("DELETE", "/saved_views/{id}"),
    ("DELETE", "/saved_views/definitions/{id}"),
    ("DELETE", "/task_templates/{id}"),
    ("DELETE", "/project_templates/{id}"),
    ("DELETE", "/time/entries/{id}"),
    ("DELETE", "/time/planned/{id}"),
    ("DELETE", "/email/drafts/{id}"),
    ("DELETE", "/email/links/{id}"),
    ("DELETE", "/messages/{type}/{id}/items/{id}"),
    ("DELETE", "/messages/{type}/{id}/threads/{id}"),
    ("DELETE", "/call/guest-chat/{id}/messages/{id}"),
    ("DELETE", "/external-chats/{id}"),
    ("DELETE", "/user/me"),
    ("DELETE", "/team"),
    ("DELETE", "/team_agents/{id}"),
];

/// Changes to who is in the team or who may join it, which reach the people
/// added, removed or invited: removing a teammate, withdrawing an invitation
/// or a join link, turning one down, and joining by a link or an offer. A
/// page at "Can use" never makes them. Background runs are not held to this
/// list. Joining by an invitation is a GET, which the teams router refuses
/// to every program.
const TEAM_MEMBERSHIP_CHANGES: &[(&str, &str)] = &[
    ("DELETE", "/team/remove/{id}"),
    ("DELETE", "/team/invite/{id}"),
    ("DELETE", "/team/invite-link"),
    ("DELETE", "/team/join/{id}"),
    ("POST", "/team/invite-link/join"),
    ("DELETE", "/gtm-invite/links/{id}"),
    ("POST", "/gtm-invite/redeem"),
];

/// Changes to the code an artifact runs: making one, publishing or restoring
/// a version. A page at "Can use" never makes them, since the code it would
/// write runs later with the credentials of everyone who opens that artifact.
/// Background runs are not held to this list: agents publish artifacts.
const ARTIFACT_CODE_CHANGES: &[(&str, &str)] = &[
    ("POST", "/artifacts"),
    ("POST", "/artifacts/{id}/versions"),
    ("POST", "/artifacts/{id}/versions/{id}/restore"),
];

/// Requests that run any of a service's writes behind one path, outside
/// every scope whatever their method: GraphQL runs mutations sent by POST or
/// over its WebSocket, which opens with a GET. The SDK sends neither. Paths
/// as document storage mounts them (its `items` router); its tests hold
/// them to the mount.
const ANY_WRITE: &[(&str, &str)] = &[
    ("POST", "/items/soup/graphql"),
    ("GET", "/items/soup/graphql/ws"),
];

/// Requests a generation session may make besides reads by method: its own
/// tools and drafting email. Paths as the SDK sends them, `{…}` one segment.
const GENERATION_WRITES: &[(&str, &str)] = &[
    ("POST", "/suggestions"),
    ("PUT", "/suggestions/topics"),
    ("PATCH", "/suggestions/{id}"),
    ("POST", "/suggestions/{id}/retire"),
    ("PUT", "/suggestions/{id}/draft"),
    ("POST", "/scheduled-actions/suggestions"),
    ("POST", "/scheduled-actions/suggestions/{id}/retire"),
    ("POST", "/email/drafts"),
    // Tool free only: the route refuses a generation session tools.
    ("POST", "/structured-completion"),
];

/// Reads the SDK sends as POST (batch lookups, search); the harness checks
/// this list against the SDK's operation catalog.
pub const POST_READS: &[(&str, &str)] = &[
    ("POST", "/crm/email-privacy/policy/validate"),
    ("POST", "/crm/email-privacy/policy/preview"),
    ("POST", "/agent-sessions/preview"),
    ("POST", "/github_pull_requests/mergeability"),
    ("POST", "/team/invite-link/team"),
    ("POST", "/user/get_names"),
    ("POST", "/user/get_names_with_email"),
    ("POST", "/ai-cost/usage"),
    ("POST", "/chats/history_batch_messages"),
    ("POST", "/decisions"),
    ("POST", "/decisions/batch"),
    ("POST", "/preview"),
    ("POST", "/email/messages/batch"),
    ("POST", "/v1/user_notifications/item/bulk"),
    ("POST", "/properties/entities/bulk"),
    ("POST", "/search"),
    ("POST", "/search/email/correspondents"),
    ("POST", "/search/simple"),
    ("POST", "/scheduled-actions/check"),
    ("POST", "/scheduled-actions/{id}/runs/usage"),
    ("POST", "/scheduled-actions/usage"),
    ("POST", "/unfurl/bulk"),
    ("POST", "/calendar-events/preview"),
    ("POST", "/call/record/preview"),
    ("POST", "/channel-labels/preview"),
    ("POST", "/channels/preview"),
    ("POST", "/crm/pipelines/{id}/rows"),
    ("POST", "/crm/previews"),
    ("POST", "/databases/query/read"),
    ("POST", "/documents/github_prs/tasks"),
    ("POST", "/documents/preview"),
    ("POST", "/documents/similarity_search"),
    ("POST", "/items/soup"),
    ("POST", "/items/soup/ast"),
    ("POST", "/items/soup/ast/grouped"),
    ("POST", "/projects/preview"),
];

impl SessionScope {
    /// Its stored name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Generation => "generation",
            Self::NoSend => "no_send",
            Self::DryRun => "dry_run",
            Self::ArtifactView => "artifact_view",
            Self::ArtifactUse => "artifact_use",
        }
    }

    /// The scope stored as `name`, if it is one.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "generation" => Some(Self::Generation),
            "no_send" => Some(Self::NoSend),
            "dry_run" => Some(Self::DryRun),
            "artifact_view" => Some(Self::ArtifactView),
            "artifact_use" => Some(Self::ArtifactUse),
            _ => None,
        }
    }

    /// The requests that reach someone else, which a run that sends
    /// nothing never makes.
    pub fn sends() -> &'static [(&'static str, &'static str)] {
        SENDS
    }

    /// The deletes that can't be undone, which a page at "Can use" never
    /// makes.
    pub fn permanent_deletes() -> &'static [(&'static str, &'static str)] {
        PERMANENT_DELETES
    }

    /// The changes to who is in the team, which a page at "Can use" never
    /// makes.
    pub fn team_membership_changes() -> &'static [(&'static str, &'static str)] {
        TEAM_MEMBERSHIP_CHANGES
    }

    /// The changes to an artifact's code, which a page at "Can use" never
    /// makes.
    pub fn artifact_code_changes() -> &'static [(&'static str, &'static str)] {
        ARTIFACT_CODE_CHANGES
    }

    /// Whether a request with `method` to `path` is inside the scope. Reads
    /// by method are, unless the path runs writes too ([`ANY_WRITE`]). A
    /// generation session makes other requests only on its list or
    /// [`POST_READS`], and a dry run or a page at "Can view" only on
    /// [`POST_READS`]; a run that sends nothing makes any but the ones that
    /// reach someone else, and a page at "Can use" neither those nor
    /// [`PERMANENT_DELETES`], [`TEAM_MEMBERSHIP_CHANGES`] nor
    /// [`ARTIFACT_CODE_CHANGES`]. `path` may
    /// carry one service prefix before the SDK's path. Credentials are not
    /// decided here: a scoped
    /// credential is a `ScopedMacroApiJwt`, which `AccountHolderOrInternal`
    /// refuses on every route that issues one.
    pub fn allows(self, method: &str, path: &str) -> bool {
        if listed(ANY_WRITE, method, path) {
            return false;
        }
        if reads_by_method(method) {
            return true;
        }
        match self {
            Self::Generation => {
                listed(GENERATION_WRITES, method, path) || listed(POST_READS, method, path)
            }
            Self::NoSend => !listed(SENDS, method, path),
            Self::ArtifactUse => {
                !listed(SENDS, method, path)
                    && !listed(PERMANENT_DELETES, method, path)
                    && !listed(TEAM_MEMBERSHIP_CHANGES, method, path)
                    && !listed(ARTIFACT_CODE_CHANGES, method, path)
            }
            Self::DryRun | Self::ArtifactView => listed(POST_READS, method, path),
        }
    }

    /// Whether the scope may change who an item is shared with. Neither
    /// does: a share reaches someone else. Routes that change sharing among
    /// other fields check their body with
    /// [`crate::context::refuse_sharing`], since a path can't tell.
    pub fn allows_sharing(self) -> bool {
        match self {
            Self::Generation
            | Self::NoSend
            | Self::DryRun
            | Self::ArtifactView
            | Self::ArtifactUse => false,
        }
    }

    /// Whether the scope may have a server fetch a URL the request names,
    /// such as importing an image from a link. None may: the fetch carries
    /// whatever the URL holds to a host the caller chooses, as a web fetch
    /// ([`SENDS`]) does. Routes that fetch for one body field among others
    /// check it with [`crate::context::may_fetch_urls`], since a path can't
    /// tell.
    pub fn allows_url_fetches(self) -> bool {
        match self {
            Self::Generation
            | Self::NoSend
            | Self::DryRun
            | Self::ArtifactView
            | Self::ArtifactUse => false,
        }
    }
}

/// The scope a credential signs (`agent_scope`), for a service that has no
/// database to look its correlation up in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignedScope {
    /// The credential signs no scope.
    Unscoped,
    /// A scope this build knows.
    Known(SessionScope),
    /// A name this build doesn't know, signed by a newer harness: only reads
    /// by method are inside it, and not those that run writes too.
    Unknown,
}

impl SignedScope {
    /// The scope signed as `claim`.
    pub fn from_claim(claim: Option<&str>) -> Self {
        match claim {
            None => Self::Unscoped,
            Some(name) => SessionScope::parse(name).map_or(Self::Unknown, Self::Known),
        }
    }

    /// Whether a request with `method` to `path` is inside the signed scope.
    pub fn allows(self, method: &str, path: &str) -> bool {
        match self {
            Self::Unscoped => true,
            Self::Known(scope) => scope.allows(method, path),
            Self::Unknown => reads_by_method(method) && !listed(ANY_WRITE, method, path),
        }
    }

    /// The signed scope, if it is one this build knows.
    pub fn known(self) -> Option<SessionScope> {
        match self {
            Self::Known(scope) => Some(scope),
            Self::Unscoped | Self::Unknown => None,
        }
    }
}

/// Requests whose method says they only read.
fn reads_by_method(method: &str) -> bool {
    matches!(method, "GET" | "HEAD" | "OPTIONS")
}

/// Whether `list` holds a request with `method` whose template `path` matches.
fn listed(list: &[(&str, &str)], method: &str, path: &str) -> bool {
    list.iter()
        .any(|(listed, template)| *listed == method && matches(path, template))
}

/// The path prefixes services are reached under through the gateway, as the
/// SDK's hosts name them.
const SERVICE_PREFIXES: &[&str] = &[
    "/agent-harness",
    "/auth",
    "/calendar",
    "/cognition",
    "/connection-gateway",
    "/contacts",
    "/dss",
    "/email",
    "/notification",
    "/scheduled-action",
    "/unfurl",
];

/// Whether `path` is `template`'s SDK path, alone or under one service
/// prefix, then alone or under one API version (`/v1`: document storage,
/// cognition and notification also serve every route under `/{version}`).
/// A `{…}` segment stands for any one segment. Segments are compared
/// percent-decoded, as routers decode the parameters they match, so
/// `/%76%31` is a version too.
pub fn matches(path: &str, template: &str) -> bool {
    let Some(template) = template_segments(template) else {
        return false;
    };
    path_forms(path)
        .iter()
        .any(|form| segments_match(form, &template))
}

/// The forms of `path` an SDK path template may match, as percent-decoded
/// segments after the leading `/`: the path itself, then without one API
/// version (`/v1`), without one service prefix ([`SERVICE_PREFIXES`]), and
/// without both. Empty when `path` doesn't start with `/`. Shared with every
/// matcher that holds a credential to SDK paths, so they normalize alike.
pub fn path_forms(path: &str) -> Vec<Vec<std::borrow::Cow<'_, str>>> {
    let segments: Vec<std::borrow::Cow<'_, str>> = path
        .trim_end_matches('/')
        .split('/')
        .map(|segment| urlencoding::decode(segment).unwrap_or(segment.into()))
        .collect();
    let Some((root, rest)) = segments.split_first() else {
        return Vec::new();
    };
    if !root.is_empty() {
        return Vec::new();
    }
    let mut forms = Vec::with_capacity(4);
    push_unversioned(&mut forms, rest);
    if let Some((prefix, rest)) = rest.split_first()
        && SERVICE_PREFIXES
            .iter()
            .any(|known| known.strip_prefix('/') == Some(prefix.as_ref()))
    {
        push_unversioned(&mut forms, rest);
    }
    forms
}

/// Push `path`, and `path` without its leading API version if it has one.
fn push_unversioned<'a>(
    forms: &mut Vec<Vec<std::borrow::Cow<'a, str>>>,
    path: &[std::borrow::Cow<'a, str>],
) {
    forms.push(path.to_vec());
    if let Some((version, rest)) = path.split_first()
        && lazy_regex::regex_is_match!(r"^v[0-9]+$", version)
    {
        forms.push(rest.to_vec());
    }
}

/// A template's segments after its leading `/`, or `None` when it doesn't
/// start with one.
pub fn template_segments(template: &str) -> Option<Vec<&str>> {
    let mut segments = template.trim_end_matches('/').split('/');
    if segments.next() != Some("") {
        return None;
    }
    Some(segments.collect())
}

/// Whether one form of a path ([`path_forms`]) is exactly `template`'s
/// segments ([`template_segments`]), a `{…}` segment standing for any one
/// non-empty segment.
pub fn segments_match(path: &[std::borrow::Cow<'_, str>], template: &[&str]) -> bool {
    path.len() == template.len()
        && path.iter().zip(template).all(|(segment, wanted)| {
            (is_parameter(wanted) && !segment.is_empty()) || segment == wanted
        })
}

/// Whether a template segment is a parameter (`{…}`).
pub fn is_parameter(segment: &str) -> bool {
    segment.starts_with('{') && segment.ends_with('}')
}
