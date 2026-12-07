//! The caller suite: what a verified caller's token says besides the user
//! (the agent and routine acting for them, the token's ID) reaches the
//! audit, through `Proxy::call_as`.
//!
//! Not in [`service_suites!`](crate::service_suites) yet: an implementation
//! whose `call_as` is the port's default (the user alone) fails it. Expand
//! [`caller_suite!`](crate::caller_suite) once `call_as` carries the caller.

use connector_core::model::{AuditEntry, Caller};
use connector_core::ports::inbound::Proxy;

use crate::World;
use crate::modes;
use crate::world::call::{api_request, read};
use crate::world::{Implementation, PROD_ORIGIN};

/// The seed every world here starts from.
const SEED: u64 = 0xca11e4;

/// The audit entries after the first `before`.
fn audited_since(world: &World, before: usize) -> Vec<AuditEntry> {
    world.audit.entries().into_iter().skip(before).collect()
}

/// A call as an agent in a routine is audited with the agent, the routine
/// and the token's ID; a call as the user alone with none of them.
pub async fn the_audit_names_the_callers_agent_routine_and_token(imp: &dyn Implementation) {
    let world = World::new(imp, SEED, PROD_ORIGIN, vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let ada = World::user("ada");
    let conn = world.connect_ok(&ada, &mode, "alice").await;

    let caller = Caller {
        user: ada.clone(),
        agent_id: Some(uuid::Uuid::from_u128(0xa6e7)),
        routine_id: Some(uuid::Uuid::from_u128(0x7017)),
        token_id: Some(uuid::Uuid::from_u128(0x70c3)),
    };
    let before = world.audit.entries().len();
    let res = world
        .service
        .call_as(&caller, &conn.id, api_request(&mode))
        .await
        .expect("the call as the agent");
    let _ = read(res).await;
    let entries = audited_since(&world, before);
    assert_eq!(entries.len(), 1, "one entry per call sent: {entries:?}");
    let entry = &entries[0];
    assert_eq!(entry.user, ada);
    assert_eq!(entry.connection, conn.id);
    assert_eq!(
        (entry.agent_id, entry.routine_id, entry.token_id),
        (caller.agent_id, caller.routine_id, caller.token_id),
        "the audit names the caller's agent, routine and token"
    );

    let before = world.audit.entries().len();
    let res = world
        .service
        .call(&ada, &conn.id, api_request(&mode))
        .await
        .expect("the call as the user");
    let _ = read(res).await;
    let entries = audited_since(&world, before);
    assert_eq!(entries.len(), 1, "one entry per call sent: {entries:?}");
    assert_eq!(
        (
            entries[0].agent_id,
            entries[0].routine_id,
            entries[0].token_id
        ),
        (None, None, None),
        "a call as the user alone names no agent, routine or token"
    );
}
