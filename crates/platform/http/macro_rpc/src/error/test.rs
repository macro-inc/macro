use pretty_assertions::assert_eq;
use tonic::{Code, Status};
use tonic_types::StatusExt;

use super::{ErrorCodes, RpcError, error_code, error_status, never_reached};

/// A service with two codes that share a gRPC code.
#[derive(Debug)]
struct Shelf;

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    strum::Display,
    strum::IntoStaticStr,
    strum::EnumString,
    strum::EnumIter,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
enum ShelfCode {
    Missing,
    Busy,
    Locked,
    Malformed,
}

impl ErrorCodes for Shelf {
    type Code = ShelfCode;

    const DOMAIN: &'static str = "shelf.example";

    fn grpc_code(code: ShelfCode) -> Code {
        match code {
            ShelfCode::Missing => Code::NotFound,
            ShelfCode::Busy | ShelfCode::Locked => Code::Unavailable,
            ShelfCode::Malformed => Code::InvalidArgument,
        }
    }

    fn invalid_argument() -> ShelfCode {
        ShelfCode::Malformed
    }
}

#[test]
fn a_domain_code_survives_the_status_even_where_grpc_codes_collide() {
    let status = error_status::<Shelf>(ShelfCode::Locked, "the shelf is locked");

    let error = RpcError::<Shelf>::from_status(&status, false);

    assert_eq!(status.code(), Code::Unavailable);
    assert_eq!(error.code(), Some(ShelfCode::Locked));
    assert_eq!(error.to_string(), "LOCKED: the shelf is locked");
}

#[test]
fn every_code_survives_the_status_as_its_reason() {
    use strum::IntoEnumIterator;

    for code in ShelfCode::iter() {
        let status = error_status::<Shelf>(code, "detail");

        assert_eq!(
            status.get_details_error_info().unwrap().reason,
            <&'static str>::from(code)
        );
        assert_eq!(error_code::<Shelf>(&status), Some(code));
    }
}

#[test]
fn an_unknown_reason_in_our_domain_is_no_code() {
    let status = Status::with_error_details(
        Code::NotFound,
        "newer server",
        tonic_types::ErrorDetails::with_error_info(
            "MOVED_AWAY",
            "shelf.example",
            std::collections::HashMap::new(),
        ),
    );

    assert_eq!(error_code::<Shelf>(&status), None);
    assert!(matches!(
        RpcError::<Shelf>::from_status(&status, false),
        RpcError::Status {
            code: Code::NotFound,
            ..
        }
    ));
}

#[test]
fn another_domains_error_info_is_not_read_as_ours() {
    let status = Status::with_error_details(
        Code::NotFound,
        "elsewhere",
        tonic_types::ErrorDetails::with_error_info(
            "MISSING",
            "other.example",
            std::collections::HashMap::new(),
        ),
    );

    assert_eq!(error_code::<Shelf>(&status), None);
}

#[test]
fn cancelled_after_the_callers_deadline_is_a_deadline() {
    let cancelled = Status::cancelled("Timeout expired");

    assert!(matches!(
        RpcError::<Shelf>::from_status(&cancelled, true),
        RpcError::DeadlineExceeded
    ));
    assert!(matches!(
        RpcError::<Shelf>::from_status(&cancelled, false),
        RpcError::Status {
            code: Code::Cancelled,
            ..
        }
    ));
}

#[test]
fn only_an_unavailable_without_a_domain_code_never_reached_the_service() {
    assert!(never_reached::<Shelf>(&Status::unavailable(
        "connection refused"
    )));
    assert!(!never_reached::<Shelf>(&error_status::<Shelf>(
        ShelfCode::Busy,
        "come back later"
    )));
    assert!(!never_reached::<Shelf>(&Status::internal("boom")));
}
