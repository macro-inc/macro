use super::{AccessLevel, SharingTeamRole};
use sqlx::postgres::PgArgumentBuffer;
use sqlx::{Encode, Postgres, Type, TypeInfo};

#[test]
fn postgres_access_level_contract() {
    assert_eq!(
        <AccessLevel as Type<Postgres>>::type_info().name(),
        r#""AccessLevel""#
    );
    for (value, expected) in [
        (AccessLevel::View, "view"),
        (AccessLevel::Comment, "comment"),
        (AccessLevel::Edit, "edit"),
        (AccessLevel::Owner, "owner"),
    ] {
        let mut buffer = PgArgumentBuffer::default();
        assert!(matches!(
            <AccessLevel as Encode<Postgres>>::encode_by_ref(&value, &mut buffer).unwrap(),
            sqlx::encode::IsNull::No
        ));
        assert_eq!(&buffer[..], expected.as_bytes());
    }
}

#[test]
fn postgres_sharing_team_role_contract() {
    assert_eq!(
        <SharingTeamRole as Type<Postgres>>::type_info().name(),
        "team_role"
    );
    for (value, expected) in [
        (SharingTeamRole::Member, "member"),
        (SharingTeamRole::Admin, "admin"),
        (SharingTeamRole::Owner, "owner"),
    ] {
        let mut buffer = PgArgumentBuffer::default();
        assert!(matches!(
            <SharingTeamRole as Encode<Postgres>>::encode_by_ref(&value, &mut buffer).unwrap(),
            sqlx::encode::IsNull::No
        ));
        assert_eq!(&buffer[..], expected.as_bytes());
    }
}
