use std::collections::HashSet;

use super::*;

#[test]
fn all_topic_names_is_non_empty_and_unique() {
    let names = all_topic_names();
    assert!(!names.is_empty());

    let unique: HashSet<_> = names.iter().collect();
    assert_eq!(
        unique.len(),
        names.len(),
        "duplicate topic names: {names:?}"
    );
}

#[test]
fn all_topic_names_includes_declared_topics() {
    assert!(all_topic_names().contains(&MacroExampleTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroDocumentsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroSoupRealtimeTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroProjectsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroInitiativesTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroPropertiesTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroTeamsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroChannelsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroMessagesTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroChannelTimelineTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroBotsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroCallsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroCallNotificationsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroWebhooksTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroMentionsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroNotificationsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroChatsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroAgentSessionsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroAgentSessionLifecycleTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroDatabasesTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroFormsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroUsersTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroPasswordsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroAgentApprovalsTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroPasswordVaultTopic::TOPIC_STR));
    assert!(all_topic_names().contains(&MacroTimeEntriesTopic::TOPIC_STR));
}
