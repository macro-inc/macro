use firecracker_host_api::ErrorCode;
use macro_rpc::error::{error_code, error_status};
use pretty_assertions::assert_eq;
use strum::IntoEnumIterator;
use tonic::Code;
use tonic_types::StatusExt;

use super::HostErrors;

#[test]
fn every_code_travels_as_its_reason_and_comes_back() {
    for code in ErrorCode::iter() {
        let status = error_status::<HostErrors>(code, "detail");

        assert_eq!(
            status.get_details_error_info().unwrap().reason,
            <&'static str>::from(code)
        );
        assert_eq!(error_code::<HostErrors>(&status), Some(code));
    }
    assert_eq!(
        <&'static str>::from(ErrorCode::GoldenNotReady),
        "GOLDEN_NOT_READY"
    );
    assert_eq!(
        <&'static str>::from(ErrorCode::GoldenInUse),
        "GOLDEN_IN_USE"
    );
}

#[test]
fn an_unknown_reason_is_no_code() {
    let status = tonic::Status::with_error_details(
        Code::FailedPrecondition,
        "from a newer agent",
        tonic_types::ErrorDetails::with_error_info(
            "IMAGE_RETIRED",
            "firecracker-host.macro.com",
            std::collections::HashMap::new(),
        ),
    );

    assert_eq!(error_code::<HostErrors>(&status), None);
}
