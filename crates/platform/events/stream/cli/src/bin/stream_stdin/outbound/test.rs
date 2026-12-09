use redis::ConnectionAddr;
use sqlx::postgres::PgSslMode;

use crate::{
    core::{parse_local_postgres_url, parse_local_redis_url},
    outbound::{build_postgres_options, build_redis_connection_info},
};

#[test]
fn builds_redis_connection_info_without_reparsing_raw_url() {
    let tcp_target = parse_local_redis_url("redis://devuser:p%40ss@127.0.0.1:6380/3")
        .expect("parse local redis");
    let tcp_info = build_redis_connection_info(&tcp_target).expect("build redis connection info");
    assert_eq!(
        tcp_info.addr(),
        &ConnectionAddr::Tcp("127.0.0.1".to_owned(), 6380)
    );
    assert_eq!(tcp_info.redis_settings().db(), 3);
    assert_eq!(tcp_info.redis_settings().username(), Some("devuser"));
    assert_eq!(tcp_info.redis_settings().password(), Some("p@ss"));

    let tls_target =
        parse_local_redis_url("rediss://[::1]:6381/1").expect("parse local rediss ipv6");
    let tls_info = build_redis_connection_info(&tls_target).expect("build rediss connection info");
    assert_eq!(
        tls_info.addr(),
        &ConnectionAddr::TcpTls {
            host: "::1".to_owned(),
            port: 6381,
            insecure: false,
            tls_params: None,
        }
    );
    assert_eq!(tls_info.redis_settings().db(), 1);
}

#[test]
fn builds_pg_connect_options_explicitly_without_pgpass() {
    let target = parse_local_postgres_url(
        "postgres://localuser:s%40cret@127.0.0.1:5433/macrodb?sslmode=disable",
    )
    .expect("parse local postgres");
    let options = build_postgres_options(&target);

    assert_eq!(options.get_host(), "127.0.0.1");
    assert_eq!(options.get_port(), 5433);
    assert_eq!(options.get_username(), "localuser");
    assert_eq!(options.get_database(), Some("macrodb"));
    assert!(matches!(options.get_ssl_mode(), PgSslMode::Disable));
    assert_eq!(options.get_application_name(), Some("stream_stdin"));
}
