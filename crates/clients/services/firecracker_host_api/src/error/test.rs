use super::ErrorCode;

#[test]
fn a_code_shows_as_its_reason_and_keeps_its_camel_case_json() {
    assert_eq!(ErrorCode::GoldenNotReady.to_string(), "GOLDEN_NOT_READY");
    assert_eq!("GOLDEN_NOT_READY".parse(), Ok(ErrorCode::GoldenNotReady));
    assert_eq!(
        serde_json::to_string(&ErrorCode::GoldenNotReady).unwrap(),
        "\"goldenNotReady\""
    );
}
