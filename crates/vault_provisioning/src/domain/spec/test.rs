use super::*;
use uuid::Uuid;

#[test]
fn the_embedded_spec_declares_the_service_and_lifecycle_roles() {
    let spec = TeamVaultSpec::embedded().expect("embedded spec");
    let team = TeamId(Uuid::from_u128(1));

    assert_eq!(
        spec.kv_config,
        KvConfig {
            max_versions: 100,
            cas_required: true
        }
    );
    assert!(spec.service_policy.contains(r#"path "passwords/data/*""#));

    let service = spec.service_role(team);
    assert_eq!(service.user_claim, "sub");
    assert_eq!(service.bound_subject, "macro-passwords-service");
    assert_eq!(
        service.bound_claims,
        [("team_id".to_owned(), team.0.to_string())].into()
    );
    assert_eq!(service.clock_skew_leeway, -1);
    assert_eq!(service.token_ttl, Duration::from_secs(60));
    assert!(service.token_no_default_policy);

    let lifecycle = spec.lifecycle_role(team);
    assert_eq!(lifecycle.user_claim, "team_id");
    assert_eq!(lifecycle.token_policies, ["passwords-lifecycle"]);
}

#[test]
fn a_spec_with_unknown_fields_or_unpinned_numbers_is_refused() {
    let spec: serde_json::Value = serde_json::from_str(EMBEDDED).expect("json");

    let mut unknown = spec.clone();
    unknown["service_role"]["token_period"] = "24h".into();
    assert!(TeamVaultSpec::parse(&unknown.to_string()).is_err());

    let mut bare_seconds = spec.clone();
    bare_seconds["lifecycle_role"]["token_ttl"] = "60".into();
    assert!(TeamVaultSpec::parse(&bare_seconds.to_string()).is_err());

    let mut number = spec;
    number["kv_config"]["max_versions"] = 100.into();
    assert!(TeamVaultSpec::parse(&number.to_string()).is_err());
}
