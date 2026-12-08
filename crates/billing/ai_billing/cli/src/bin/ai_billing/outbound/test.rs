use super::*;
use std::process::Command;

const SECRET: &str = "postgres://operator:placeholder@db.example.com/macrodb";

#[test]
fn accepts_explicit_database_target_and_defaults_to_postgres_port() {
    let options = parse_connection(SECRET).unwrap();
    assert_eq!(options.get_host(), "db.example.com");
    assert_eq!(options.get_port(), 5432);
    assert_eq!(options.get_database(), Some("macrodb"));
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
}

#[test]
fn rejects_implicit_or_overridden_connection_fields() {
    for input in [
        "postgres://",
        "postgres://operator@db.example.com/macrodb",
        "postgres://operator:placeholder@db.example.com",
        "postgres://operator:placeholder@db.example.com/macrodb?host=elsewhere.example.com",
        "postgres://operator:placeholder@db.example.com/macrodb?options=-c+search_path%3Dother",
    ] {
        assert!(parse_connection(input).is_err(), "{input}");
    }
}

#[test]
fn ambient_pg_settings_cannot_change_connection_options() {
    const CHILD: &str = "AI_BILLING_TEST_PG_CHILD";
    if let Some(mode) = std::env::var_os(CHILD) {
        let mode = mode.to_string_lossy();
        if mode == "overridden" {
            let options = parse_connection(&format!("{SECRET}?sslmode=disable")).unwrap();
            assert_eq!(options.get_host(), "db.example.com");
            assert_eq!(options.get_port(), 5432);
            assert_eq!(options.get_username(), "operator");
            assert_eq!(options.get_database(), Some("macrodb"));
            assert_eq!(options.get_application_name(), Some("ai-billing"));
            assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
            assert!(options.get_options().is_none());
            assert!(options.get_socket().is_none());
            assert!(!format!("{options:?}").contains("ambient-placeholder"));
        } else {
            let error = parse_connection(SECRET).unwrap_err();
            assert!(error.to_string().contains(&format!("Unset {mode}")));
        }
        return;
    }

    for mode in ["overridden", "PGOPTIONS", "PGSSLCERT", "PGSSLKEY"] {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "outbound::test::ambient_pg_settings_cannot_change_connection_options",
            ])
            .env(CHILD, mode);
        for name in UNSUPPORTED_PG_ENV {
            command.env_remove(name);
        }
        if mode == "overridden" {
            command.envs([
                ("PGHOST", "elsewhere.example.com"),
                ("PGHOSTADDR", "192.0.2.10"),
                ("PGPORT", "1234"),
                ("PGUSER", "ambient-placeholder"),
                ("PGPASSWORD", "ambient-placeholder"),
                ("PGDATABASE", "ambient-placeholder"),
                ("PGSSLMODE", "disable"),
                ("PGSSLROOTCERT", "/ambient-placeholder.pem"),
                ("PGAPPNAME", "ambient-placeholder"),
            ]);
        } else {
            command.env(mode, "ambient-placeholder");
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{mode}: {output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("running 1 test"));
    }
}
