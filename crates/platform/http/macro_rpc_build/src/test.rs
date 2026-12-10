use pretty_assertions::assert_eq;

use super::codegen::{
    generate_packages, naive_snake_case, resolve_proto_type, sanitize_identifier, to_shouty_snake,
    to_snake, to_upper_camel,
};
use super::proto_files;

#[test]
fn every_proto_under_the_root_is_found_in_order_and_nothing_else() {
    let root = tempfile::tempdir().unwrap();
    for file in [
        "shelf/v2/shelf.proto",
        "shelf/v1/shelf.proto",
        "shelf/v1/README.md",
        "a/v1/a.proto",
    ] {
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    let found: Vec<_> = proto_files(root.path())
        .unwrap()
        .into_iter()
        .map(|path| path.strip_prefix(root.path()).unwrap().to_owned())
        .collect();

    assert_eq!(
        found,
        [
            "a/v1/a.proto",
            "shelf/v1/shelf.proto",
            "shelf/v2/shelf.proto"
        ]
        .map(std::path::PathBuf::from)
        .to_vec()
    );
}

#[test]
fn a_missing_root_is_an_error() {
    assert!(proto_files(std::path::Path::new("no/such/proto")).is_err());
}

#[test]
fn identifier_helpers_match_prost_and_tonic_conventions() {
    assert_eq!(to_snake("GetGoogleAccessToken"), "get_google_access_token");
    assert_eq!(to_snake("HTTPStatus"), "http_status");
    assert_eq!(to_snake("OAuthToken"), "o_auth_token");
    assert_eq!(to_snake("Type"), "r#type");
    assert_eq!(to_snake("Match"), "r#match");

    assert_eq!(to_upper_camel("ProviderTokens"), "ProviderTokens");
    assert_eq!(to_upper_camel("HTTPStatus"), "HttpStatus");
    assert_eq!(to_upper_camel("OAuthToken"), "OAuthToken");

    assert_eq!(
        to_shouty_snake("GetGoogleAccessToken"),
        "GET_GOOGLE_ACCESS_TOKEN"
    );
    assert_eq!(to_shouty_snake("HTTPStatus"), "HTTP_STATUS");
    assert_eq!(to_shouty_snake("OAuthToken"), "O_AUTH_TOKEN");

    assert_eq!(naive_snake_case("ProviderTokens"), "provider_tokens");
    assert_eq!(naive_snake_case("HttpStatus"), "http_status");
    assert_eq!(naive_snake_case("OAuthTokens"), "o_auth_tokens");

    assert_eq!(sanitize_identifier("type"), "r#type");
    assert_eq!(sanitize_identifier("gen"), "r#gen");
    assert_eq!(sanitize_identifier("super"), "super_");
    assert_eq!(sanitize_identifier("Self"), "Self_");
    assert_eq!(sanitize_identifier("123foo"), "_123foo");
}

#[test]
fn resolve_proto_type_handles_same_package_nested_well_known_and_cross_package() {
    assert_eq!(
        resolve_proto_type("auth.v1", ".auth.v1.GetTokenRequest"),
        "GetTokenRequest"
    );
    assert_eq!(
        resolve_proto_type("auth.v1", ".auth.v1.Outer.Inner"),
        "outer::Inner"
    );
    assert_eq!(
        resolve_proto_type("auth.v1", ".auth.v1.HTTPStatus.OAuthPayload"),
        "http_status::OAuthPayload"
    );
    assert_eq!(
        resolve_proto_type("auth.v1", ".google.protobuf.Empty"),
        "()"
    );
    assert_eq!(
        resolve_proto_type("auth.v1", ".google.protobuf.Timestamp"),
        "::prost_types::Timestamp"
    );
    assert_eq!(
        resolve_proto_type("auth.v1", ".google.protobuf.StringValue"),
        "::std::string::String"
    );
    assert_eq!(
        resolve_proto_type("auth.v1", ".shared.v1.AccountId"),
        "super::super::shared::v1::AccountId"
    );
}

#[test]
fn generate_packages_emits_typed_wrappers_for_multi_service_proto() {
    let root = tempfile::tempdir().unwrap();
    let proto_path = root.path().join("demo/v1/demo.proto");
    std::fs::create_dir_all(proto_path.parent().unwrap()).unwrap();
    std::fs::write(
        &proto_path,
        r#"
syntax = "proto3";
package demo.v1;

import "google/protobuf/empty.proto";

service ProviderTokens {
  rpc GetGoogleAccessToken(GetReq) returns (GetResp);
  rpc HTTPStatus(Outer.Inner) returns (google.protobuf.Empty);
  rpc OAuthToken(GetReq) returns (GetResp);
}

service Streams {
  rpc Exec(stream Chunk) returns (stream Chunk);
}

message GetReq {}
message GetResp {}
message Outer {
  message Inner {}
}
message Chunk {}
"#,
    )
    .unwrap();

    let descriptors = protox::compile([&proto_path], [root.path()]).unwrap();
    let generated = generate_packages(&descriptors);

    assert_eq!(
        generated.keys().cloned().collect::<Vec<_>>(),
        vec!["demo.v1.macro_rpc.rs".to_owned()]
    );
    let code = &generated["demo.v1.macro_rpc.rs"];
    assert!(code.contains("pub mod methods"));
    assert!(code.contains("pub const GET_GOOGLE_ACCESS_TOKEN: ::macro_rpc::client::Method"));
    assert!(code.contains("service: \"demo.v1.ProviderTokens\""));
    assert!(code.contains("method: \"HTTPStatus\""));
    assert!(code.contains("pub enum Rpc"));
    assert!(code.contains("ProviderTokensGetGoogleAccessToken"));
    assert!(code.contains("ProviderTokensHttpStatus"));
    assert!(code.contains("ProviderTokensOAuthToken"));
    assert!(code.contains("StreamsExec"));
    assert!(code.contains("pub enum ProviderTokensRpc"));
    assert!(code.contains("pub enum StreamsRpc"));
    assert!(code.contains("pub struct ProviderTokensRpcClient"));
    assert!(code.contains("pub struct StreamsRpcClient"));
    assert!(code.contains("request: outer::Inner"));
    assert!(code.contains("pub struct AuthorizedProviderTokens<Inner, Policy>"));
    assert!(code.contains("pub struct AuthorizedStreams<Inner, Policy>"));
    assert!(code.contains("type ExecStream = Inner::ExecStream;"));
    assert!(code.contains("::macro_rpc::client::bidirectional("));
}
