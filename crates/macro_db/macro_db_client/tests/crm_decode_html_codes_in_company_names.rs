use sqlx::{Pool, Postgres};

/// CI clones every test database from a `template1` that already holds the macrodb
/// schema (`just setup_test_template`). This test builds its own schema, so it
/// starts from an empty `public` schema.
const EMPTY_PUBLIC_SCHEMA: &str = "DROP SCHEMA public CASCADE; CREATE SCHEMA public;";

const MIGRATION: &str =
    include_str!("../migrations/20261210105612_crm_decode_html_codes_in_company_names.sql");

const NAMES: &[(&str, Option<&str>, Option<&str>)] = &[
    (
        "websites.example.com",
        Some("Proseware | Websites &amp; automation"),
        Some("Proseware | Websites & automation"),
    ),
    ("rd.example.com", Some("R&amp;D Labs"), Some("R&D Labs")),
    (
        "spaces.example.com",
        Some("North&nbsp;&nbsp;Star  Co "),
        Some("North Star Co"),
    ),
    (
        "brackets.example.com",
        Some("&lt;Acme&gt; &quot;Tools&quot;"),
        Some("<Acme> \"Tools\""),
    ),
    (
        "accents.example.com",
        Some("Caf&eacute; &#39;Sol&#x27; &trade;"),
        Some("Café 'Sol' ™"),
    ),
    (
        "twice.example.com",
        Some("Tom &amp;amp; Jerry"),
        Some("Tom &amp; Jerry"),
    ),
    (
        "unknown.example.com",
        Some("Black &Widgetry; Co"),
        Some("Black &Widgetry; Co"),
    ),
    (
        "invalid.example.com",
        Some("Zero &#0; Surrogate &#xD800; Control &#150; Co"),
        Some("Zero &#0; Surrogate &#xD800; Control &#150; Co"),
    ),
    (
        "unicode-space.example.com",
        Some("North\u{202f}Star\u{85}&amp;\u{3000}Co"),
        Some("North Star & Co"),
    ),
    ("only-space.example.com", Some("&nbsp;"), None),
    ("plain.example.com", Some("AT&T Shop"), Some("AT&T Shop")),
    ("unnamed.example.com", None, None),
];

const DESCRIPTIONS: &[(&str, Option<&str>, Option<&str>)] = &[
    (
        "described.example.com",
        Some("We build websites &amp; automation&nbsp;for &lt;small&gt; teams."),
        Some("We build websites & automation for <small> teams."),
    ),
    (
        "described-twice.example.com",
        Some("Fish &amp;amp; chips"),
        Some("Fish &amp; chips"),
    ),
    (
        "numeric-description.example.com",
        Some("Tea &#38; cake &#x2013; daily, &Widgetry; &#150; kept"),
        Some("Tea & cake \u{2013} daily, &Widgetry; &#150; kept"),
    ),
    ("blank-description.example.com", Some("&nbsp; &nbsp;"), None),
    ("no-description.example.com", None, None),
    (
        "untouched-description.example.com",
        Some("Plain  text,   kept as stored"),
        Some("Plain  text,   kept as stored"),
    ),
];

#[sqlx::test(migrations = false)]
async fn migration_decodes_html_codes_in_directory_names_and_descriptions_in_one_pass(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA).execute(&pool).await?;
    sqlx::raw_sql(
        r#"
        CREATE TABLE crm_domain_directory (
            id UUID PRIMARY KEY,
            domain TEXT NOT NULL UNIQUE,
            name TEXT,
            description TEXT
        );
        "#,
    )
    .execute(&pool)
    .await?;
    for (domain, stored, _) in NAMES {
        sqlx::query("INSERT INTO crm_domain_directory (id, domain, name) VALUES ($1, $2, $3)")
            .bind(uuid::Uuid::now_v7())
            .bind(domain)
            .bind(stored)
            .execute(&pool)
            .await?;
    }
    for (domain, stored, _) in DESCRIPTIONS {
        sqlx::query(
            "INSERT INTO crm_domain_directory (id, domain, name, description) VALUES ($1, $2, $3, $4)",
        )
        .bind(uuid::Uuid::now_v7())
        .bind(domain)
        .bind("Plain  Co")
        .bind(stored)
        .execute(&pool)
        .await?;
    }

    let mut transaction = pool.begin().await?;
    sqlx::raw_sql(MIGRATION).execute(&mut *transaction).await?;
    transaction.commit().await?;

    for (domain, _, expected) in NAMES {
        let name = sqlx::query_scalar::<_, Option<String>>(
            "SELECT name FROM crm_domain_directory WHERE domain = $1",
        )
        .bind(domain)
        .fetch_one(&pool)
        .await?;
        assert_eq!(name.as_deref(), *expected, "{domain}");
    }
    for (domain, _, expected) in DESCRIPTIONS {
        let (name, description) = sqlx::query_as::<_, (Option<String>, Option<String>)>(
            "SELECT name, description FROM crm_domain_directory WHERE domain = $1",
        )
        .bind(domain)
        .fetch_one(&pool)
        .await?;
        assert_eq!(name.as_deref(), Some("Plain  Co"), "{domain}");
        assert_eq!(description.as_deref(), *expected, "{domain}");
    }
    Ok(())
}
