use super::*;

fn claims(extra: serde_json::Value) -> MacroApiToken {
    let mut claims = serde_json::json!({
        "exp": 1,
        "iss": "macro",
        "fusion_user_id": "fusion",
        "macro_user_id": "macro|someone@example.com",
        "macro_organization_id": null,
    });
    claims
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(claims).unwrap()
}

/// Tokens minted before runs were signed, and dry runs, name no run.
#[test]
fn a_token_without_run_claims_names_no_run() {
    let token = claims(serde_json::json!({ "routine_id": Uuid::from_u128(1) }));
    assert_eq!(token.routine_run(), None);
    let token = claims(serde_json::json!({
        "routine_run_id": Uuid::from_u128(2),
        "routine_root_id": Uuid::from_u128(3),
    }));
    assert_eq!(token.routine_run(), None);
}

#[test]
fn a_run_token_names_its_run_and_step() {
    let token = claims(serde_json::json!({
        "routine_id": Uuid::from_u128(1),
        "routine_run_id": Uuid::from_u128(2),
        "routine_root_id": Uuid::from_u128(3),
        "routine_step": 4,
    }));
    assert_eq!(
        token.routine_run(),
        Some(RoutineRun {
            routine_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
            root_id: Uuid::from_u128(3),
            step: Some(4),
        })
    );
}

#[test]
fn a_token_without_the_cascade_claim_decodes_without_one() {
    let token = claims(serde_json::json!({ "routine_id": Uuid::from_u128(1) }));
    assert_eq!(token.routine_cascade, None);
    let json = serde_json::to_value(&token).unwrap();
    assert!(json.get("routine_cascade").is_none());
}

#[test]
fn the_cascade_claim_round_trips() {
    let cascade = RoutineCascade {
        id: Uuid::from_u128(1),
        run_id: Uuid::from_u128(2),
        path: vec![Uuid::from_u128(3), Uuid::from_u128(4)],
    };
    let token = claims(serde_json::json!({ "routine_cascade": cascade }));
    assert_eq!(token.routine_cascade, Some(cascade.clone()));
    let back: MacroApiToken =
        serde_json::from_value(serde_json::to_value(&token).unwrap()).unwrap();
    assert_eq!(back.routine_cascade, Some(cascade));
}
