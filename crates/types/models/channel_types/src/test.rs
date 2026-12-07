use super::{ChannelType, ParticipantRole};
use std::str::FromStr;

#[test]
fn channel_type_spellings() {
    let cases = [
        (ChannelType::Public, "public"),
        (ChannelType::Private, "private"),
        (ChannelType::DirectMessage, "direct_message"),
        (ChannelType::Team, "team"),
    ];
    for (channel_type, spelling) in cases {
        assert_eq!(
            serde_json::to_string(&channel_type).unwrap(),
            format!("\"{spelling}\"")
        );
        assert_eq!(
            serde_json::from_str::<ChannelType>(&format!("\"{spelling}\"")).unwrap(),
            channel_type
        );
        assert_eq!(channel_type.to_string(), spelling);
        assert_eq!(ChannelType::from_str(spelling).unwrap(), channel_type);
    }
}

#[test]
fn participant_role_spellings() {
    let cases = [
        (ParticipantRole::Owner, "owner"),
        (ParticipantRole::Admin, "admin"),
        (ParticipantRole::Member, "member"),
    ];
    for (role, spelling) in cases {
        assert_eq!(
            serde_json::to_string(&role).unwrap(),
            format!("\"{spelling}\"")
        );
        assert_eq!(
            serde_json::from_str::<ParticipantRole>(&format!("\"{spelling}\"")).unwrap(),
            role
        );
        assert_eq!(ParticipantRole::from_str(spelling).unwrap(), role);
    }
    assert_eq!(ParticipantRole::default(), ParticipantRole::Member);
    assert_eq!(
        ParticipantRole::from_str("guest").unwrap_err(),
        "unknown participant role: guest"
    );
}

#[cfg(feature = "sqlx")]
#[test]
fn postgres_type_names() {
    use sqlx::{Postgres, Type, TypeInfo};

    assert_eq!(
        <ChannelType as Type<Postgres>>::type_info().name(),
        "comms_channel_type"
    );
    assert_eq!(
        <ParticipantRole as Type<Postgres>>::type_info().name(),
        "comms_participant_role"
    );
}

#[cfg(feature = "schema")]
#[test]
fn channel_type_schema_contract() {
    use utoipa::{PartialSchema, ToSchema};

    assert_eq!(ChannelType::name(), "ChannelType");
    let schema = serde_json::to_value(ChannelType::schema()).unwrap();
    assert_eq!(schema["type"], "string");
    assert_eq!(
        schema["enum"],
        serde_json::json!(["public", "private", "direct_message", "team"])
    );
}

#[cfg(feature = "sqlx")]
#[test]
fn postgres_enum_encoding_contract() {
    use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType};
    use sqlx::{Decode, Encode, Postgres, Type};

    fn assert_postgres_traits<T>()
    where
        T: Type<Postgres> + PgHasArrayType,
        for<'q> T: Encode<'q, Postgres> + Decode<'q, Postgres>,
        Vec<T>: Type<Postgres>,
        for<'q> Vec<T>: Encode<'q, Postgres> + Decode<'q, Postgres>,
    {
    }

    assert_postgres_traits::<ChannelType>();
    assert_postgres_traits::<ParticipantRole>();

    for (value, expected) in [
        (ChannelType::Public, "public"),
        (ChannelType::Private, "private"),
        (ChannelType::DirectMessage, "direct_message"),
        (ChannelType::Team, "team"),
    ] {
        let mut buffer = PgArgumentBuffer::default();
        assert!(matches!(
            <ChannelType as Encode<Postgres>>::encode_by_ref(&value, &mut buffer).unwrap(),
            sqlx::encode::IsNull::No
        ));
        assert_eq!(&buffer[..], expected.as_bytes());
    }

    for (value, expected) in [
        (ParticipantRole::Owner, "owner"),
        (ParticipantRole::Admin, "admin"),
        (ParticipantRole::Member, "member"),
    ] {
        let mut buffer = PgArgumentBuffer::default();
        assert!(matches!(
            <ParticipantRole as Encode<Postgres>>::encode_by_ref(&value, &mut buffer).unwrap(),
            sqlx::encode::IsNull::No
        ));
        assert_eq!(&buffer[..], expected.as_bytes());
    }
}
