use super::{AttachmentKind, ReferencedShareItemType};

#[test]
fn from_raw_accepts_email_aliases_as_thread() {
    assert_eq!(
        ReferencedShareItemType::from_raw("thread"),
        Some(ReferencedShareItemType::EmailThread)
    );
    assert_eq!(
        ReferencedShareItemType::from_raw("email"),
        Some(ReferencedShareItemType::EmailThread)
    );
    assert_eq!(
        ReferencedShareItemType::from_raw("email_thread"),
        Some(ReferencedShareItemType::EmailThread)
    );
    assert_eq!(ReferencedShareItemType::EmailThread.as_str(), "thread");
}

#[test]
fn from_raw_rejects_unknown_types() {
    assert_eq!(ReferencedShareItemType::from_raw("unknown"), None);
    assert_eq!(ReferencedShareItemType::from_raw(""), None);
}

#[test]
fn reference_lookup_types_include_email_aliases_for_threads() {
    for requested in ["thread", "email", "email_thread"] {
        let types = ReferencedShareItemType::reference_lookup_types(requested);
        assert!(types.contains(&"thread".to_string()), "{requested}");
        assert!(types.contains(&"email".to_string()), "{requested}");
        assert!(types.contains(&"email_thread".to_string()), "{requested}");
    }

    assert_eq!(
        ReferencedShareItemType::reference_lookup_types("document"),
        vec!["document".to_string()]
    );
}

#[test]
fn attachment_kinds_name_media_and_files_and_nothing_else() {
    assert_eq!(AttachmentKind::of("static/image"), AttachmentKind::Image);
    assert_eq!(AttachmentKind::of("static/video"), AttachmentKind::Video);
    assert_eq!(
        AttachmentKind::of("static/audio"),
        AttachmentKind::VoiceMemo
    );
    assert_eq!(AttachmentKind::of("document"), AttachmentKind::File);
    for other in ["channel", "project", "crm_company", "something/new"] {
        assert_eq!(AttachmentKind::of(other), AttachmentKind::Other, "{other}");
    }
}

#[test]
fn create_channel_type_rejects_public() {
    let parsed = serde_json::from_value::<super::CreateChannelType>(serde_json::json!("public"));
    assert!(parsed.is_err());
}

#[test]
fn create_channel_type_maps_to_channel_type() {
    for (raw, expected) in [
        ("private", super::ChannelType::Private),
        ("direct_message", super::ChannelType::DirectMessage),
        ("team", super::ChannelType::Team),
    ] {
        let parsed: super::CreateChannelType =
            serde_json::from_value(serde_json::json!(raw)).unwrap();
        assert_eq!(super::ChannelType::from(parsed), expected, "{raw}");
    }
}
