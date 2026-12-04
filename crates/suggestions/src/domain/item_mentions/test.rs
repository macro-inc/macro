use model_entity::EntityType;

use super::item_mentions;
use crate::domain::model::Target;

fn target(entity_type: EntityType, id: &str, part: Option<&str>) -> Target {
    Target {
        entity_type,
        entity_id: id.to_owned(),
        part_id: part.map(str::to_owned),
    }
}

#[test]
fn each_item_becomes_the_chip_chat_attaches() {
    let mentions = item_mentions(&[
        target(EntityType::Channel, "c1", Some("m1")),
        target(EntityType::EmailThread, "t1", Some("msg")),
        target(EntityType::Document, "d1", None),
    ]);

    assert_eq!(
        mentions,
        concat!(
            r#"<m-document-mention>{"documentId":"c1","blockName":"channel","documentName":"","blockParams":{"channel_message_id":"m1"},"collapsed":false}</m-document-mention>"#,
            " ",
            r#"<m-document-mention>{"documentId":"t1","blockName":"email","documentName":"","blockParams":{"email_message_id":"msg"},"collapsed":false}</m-document-mention>"#,
            " ",
            r#"<m-document-mention>{"documentId":"d1","blockName":"md","documentName":"","blockParams":{},"collapsed":false}</m-document-mention>"#,
        )
    );
}

#[test]
fn a_whole_channel_has_no_message_and_kinds_without_a_chip_are_left_out() {
    let mentions = item_mentions(&[
        target(EntityType::Channel, "c1", None),
        target(EntityType::AgentSession, "s1", None),
    ]);

    assert_eq!(
        mentions,
        r#"<m-document-mention>{"documentId":"c1","blockName":"channel","documentName":"","blockParams":{},"collapsed":false}</m-document-mention>"#
    );
    assert_eq!(item_mentions(&[]), "");
}
