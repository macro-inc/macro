use super::{AccessLevel, TeamRole};
use sqlx::postgres::{PgArgumentBuffer, PgHasArrayType};
use sqlx::{Decode, Encode, Postgres, Type, TypeInfo};

#[test]
fn postgres_team_role_contract() {
    fn assert_postgres_traits<T>()
    where
        T: Type<Postgres> + PgHasArrayType,
        for<'q> T: Encode<'q, Postgres> + Decode<'q, Postgres>,
        Vec<T>: Type<Postgres>,
        for<'q> Vec<T>: Encode<'q, Postgres> + Decode<'q, Postgres>,
    {
    }
    assert_postgres_traits::<TeamRole>();
    assert_eq!(
        <TeamRole as Type<Postgres>>::type_info().name(),
        "\"team_role\""
    );
    for (value, expected) in [
        (TeamRole::Member, "member"),
        (TeamRole::Admin, "admin"),
        (TeamRole::Owner, "owner"),
    ] {
        let mut buffer = PgArgumentBuffer::default();
        assert!(matches!(
            <TeamRole as Encode<Postgres>>::encode_by_ref(&value, &mut buffer).unwrap(),
            sqlx::encode::IsNull::No
        ));
        assert_eq!(&buffer[..], expected.as_bytes());
    }
}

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
