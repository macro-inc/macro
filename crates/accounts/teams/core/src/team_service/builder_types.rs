//! Concrete output types for replacing individual team-service ports.

use super::{
    ContactsEnqueuer, CrmEnqueuer, CustomerRepository, MacroEventBroker, NotificationIngress,
    OpenSeatRelease, OwnedEntityCleanup, TeamAnalytics, TeamChannels, TeamCrmSettingsRepository,
    TeamRepository, TeamServiceImpl, UserRolesAndPermissionsService,
};

/// The concrete service type after replacing one builder dependency.
///
/// Implemented for `TeamServiceImpl`; each output is that same service type
/// with exactly one port parameter replaced. There is no runtime wrapper.
pub trait TeamServiceBuilderTypes {
    /// The service with its contacts enqueuer replaced.
    type WithContactsEnqueuer<Port: ContactsEnqueuer>;
    /// The service with its event broker replaced.
    type WithEventBroker<Port: MacroEventBroker>;
    /// The service with its open seat release replaced.
    type WithOpenSeatRelease<Port: OpenSeatRelease>;
    /// The service with its owned entity cleanup replaced.
    type WithOwnedEntityCleanup<Port: OwnedEntityCleanup>;
}

impl<Provider: stripe_provider::StripeTypes, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
    TeamServiceBuilderTypes
    for TeamServiceImpl<Provider, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
where
    TR: TeamRepository<Provider>,
    CR: CustomerRepository<Provider>,
    CS: TeamChannels,
    URPS: UserRolesAndPermissionsService,
    NI: NotificationIngress,
    CE: CrmEnqueuer,
    TCRMS: TeamCrmSettingsRepository,
    TA: TeamAnalytics,
    CNE: ContactsEnqueuer,
    EB: MacroEventBroker,
    OSR: OpenSeatRelease,
    OEC: OwnedEntityCleanup,
{
    type WithContactsEnqueuer<Port: ContactsEnqueuer> =
        TeamServiceImpl<Provider, TR, CR, CS, URPS, NI, CE, TCRMS, TA, Port, EB, OSR, OEC>;
    type WithEventBroker<Port: MacroEventBroker> =
        TeamServiceImpl<Provider, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, Port, OSR, OEC>;
    type WithOpenSeatRelease<Port: OpenSeatRelease> =
        TeamServiceImpl<Provider, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, Port, OEC>;
    type WithOwnedEntityCleanup<Port: OwnedEntityCleanup> =
        TeamServiceImpl<Provider, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, Port>;
}
