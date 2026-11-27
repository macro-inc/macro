//! Concrete SDK binding for team service constructors.

/// The existing service argument order, bound to the concrete SDK types.
pub type TeamServiceImpl<
    TR,
    CR,
    CS,
    URPS,
    NI,
    CE,
    TCRMS,
    TA = teams_core::team_analytics::NoOpTeamAnalytics,
    CNE = teams_core::contacts_enqueuer::NoOpContactsEnqueuer,
    EB = macro_event_broker_core::NoopMacroEventBroker,
    OSR = teams_core::open_seat_release::NoOpOpenSeatRelease,
    OEC = teams_core::owned_entity_cleanup::UnwiredOwnedEntityCleanup,
> = teams_core::team_service::TeamServiceImpl<
    stripe_sdk_types::StripeSdk,
    TR,
    CR,
    CS,
    URPS,
    NI,
    CE,
    TCRMS,
    TA,
    CNE,
    EB,
    OSR,
    OEC,
>;
