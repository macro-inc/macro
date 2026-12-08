use crate::outbound::{RecoveryQueue, RecoveryRepository};
use email_core::scheduled_delivery::recovery::ScheduledRecovery;

#[derive(Clone)]
pub struct Context {
    pub recovery: ScheduledRecovery<RecoveryRepository, RecoveryQueue>,
}
