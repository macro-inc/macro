use sqlx::{Decode, Encode, Postgres, Type, encode::IsNull, postgres::PgArgumentBuffer};

use super::LinkShare;

#[test]
fn encodes_as_postgres_text() {
    assert_eq!(
        <LinkShare as Type<Postgres>>::type_info(),
        <String as Type<Postgres>>::type_info()
    );
    assert!(<LinkShare as Type<Postgres>>::compatible(
        &<String as Type<Postgres>>::type_info()
    ));

    let mut buffer = PgArgumentBuffer::default();
    let is_null = <LinkShare as Encode<Postgres>>::encode_by_ref(&LinkShare::Team, &mut buffer)
        .expect("TEAM should encode as PostgreSQL TEXT");

    assert!(matches!(is_null, IsNull::No));
    assert_eq!(buffer.as_slice(), b"TEAM");
}

#[test]
fn supports_postgres_text_decoding() {
    fn assert_decode<T>()
    where
        for<'value> T: Decode<'value, Postgres>,
    {
    }

    assert_decode::<LinkShare>();
}
