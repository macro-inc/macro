use super::LabelManagementRollout;
use macro_user_id::user_id::MacroUserIdStr;

#[tokio::test]
async fn label_management_is_off_when_posthog_cannot_answer() {
    let user = MacroUserIdStr::parse_from_str("macro|person@example.com").unwrap();
    let unreachable = feature_flags_outbound::FeatureFlagsClient::from_reader(
        feature_flags_outbound::Reader::PostHog(
            feature_flags_outbound::posthog::PostHogFeatureFlags::new(
                "http://127.0.0.1:9",
                "placeholder".to_owned(),
                std::time::Duration::from_secs(3),
                macro_env::Environment::Develop,
            )
            .unwrap(),
        ),
        macro_env::Environment::Develop,
    );

    assert!(
        !LabelManagementRollout::new(unreachable)
            .enabled(&user)
            .await
    );
}
