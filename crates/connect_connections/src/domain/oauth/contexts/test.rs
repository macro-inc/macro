use uuid::Uuid;

use super::{
    api_key_context, client_context, customer_client_context, slack_bot_context, state_context,
    tenant_client_context,
};

/// These contexts seal stored grants, clients and keys: a changed value makes
/// every stored envelope unreadable.
#[test]
fn encryption_contexts_never_change() {
    let connection = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
    assert_eq!(
        state_context("state-1").to_string(),
        "f36b45ae-8188-09ee-24ae-2489edabfe3c"
    );
    assert_eq!(
        slack_bot_context(connection).to_string(),
        "6a141386-8306-2609-afb3-3fd456880233"
    );
    assert_eq!(
        client_context(
            "https://vendor.example",
            "https://connect.example/v1/oauth/callback"
        )
        .to_string(),
        "3e78bdf5-5dbb-ec25-5a99-ce89615ba014"
    );
    assert_eq!(
        tenant_client_context("zendesk", "acme", "client-1").to_string(),
        "368052ce-9d12-5e4d-8282-19bd5961adb5"
    );
    assert_eq!(
        api_key_context("session-token").to_string(),
        "d9de3f95-ca66-25e8-247c-2bafc26cc9cd"
    );
    assert_eq!(
        customer_client_context("slack", "123.456").to_string(),
        "adff52b1-61c4-e9f3-dd46-fdcabf6d3eb2"
    );
}
