use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use documents_core::content::DocumentContentFailure;
use http_body_util::BodyExt;
use office_assets_core::OfficeAssetError;
use office_runtime_core::OfficeRuntimeError;
use opc_core::{BlobRef, OpcError, PartPath, Sha256Hex, ValidationError};
use slides_core::SlidesError;
use word_core::WordError;

use super::OfficeRuntimeRejection;

#[tokio::test]
async fn maps_every_office_runtime_error_to_expected_http_status_and_headers() {
    let sha = Sha256Hex::digest(b"a");
    let blob_ref = BlobRef::from_document_sha256(&sha);

    let cases: Vec<(OfficeRuntimeError, StatusCode, bool)> = vec![
        (
            OfficeRuntimeError::Unauthorized,
            StatusCode::FORBIDDEN,
            false,
        ),
        (OfficeRuntimeError::NotFound, StatusCode::NOT_FOUND, false),
        (
            OfficeRuntimeError::LegacyArchiveMissing,
            StatusCode::NOT_FOUND,
            false,
        ),
        (
            OfficeRuntimeError::Asset(OfficeAssetError::NotFound(blob_ref.clone())),
            StatusCode::NOT_FOUND,
            false,
        ),
        (
            OfficeRuntimeError::UnsupportedFileType,
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Word(WordError::NotWordDocument {
                part: PartPath::parse("/xl/workbook.xml").expect("part"),
                content_type: Some(
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
                ),
            }),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Word(WordError::Opc(OpcError::Zip(
                "invalid zip header".to_owned(),
            ))),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Word(WordError::Opc(OpcError::MissingPart(
                "/word/document.xml".to_owned(),
            ))),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Slides(SlidesError::NotPresentation {
                part: PartPath::parse("/word/document.xml").expect("part"),
                content_type: Some(
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                        .to_owned(),
                ),
            }),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Slides(SlidesError::Opc(OpcError::Zip(
                "invalid zip header".to_owned(),
            ))),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Slides(SlidesError::Opc(OpcError::MissingPart(
                "/ppt/presentation.xml".to_owned(),
            ))),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Asset(OfficeAssetError::Opc(OpcError::Zip(
                "not a zip archive".to_owned(),
            ))),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::InvalidAsset("bad sha".to_owned()),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::InvalidRequest("bad json".to_owned()),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Asset(OfficeAssetError::EmptyPayload),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::Asset(OfficeAssetError::InvalidBlobRef(ValidationError::Empty {
                kind: "BlobRef",
            })),
            StatusCode::BAD_REQUEST,
            false,
        ),
        (
            OfficeRuntimeError::LegacyRoomSchema,
            StatusCode::CONFLICT,
            false,
        ),
        (
            OfficeRuntimeError::LegacyArchivePending,
            StatusCode::CONFLICT,
            true,
        ),
        (OfficeRuntimeError::ConflictBusy, StatusCode::CONFLICT, true),
        (
            OfficeRuntimeError::LegacyArchiveFailed(Some(
                DocumentContentFailure::PasswordProtected,
            )),
            StatusCode::UNPROCESSABLE_ENTITY,
            false,
        ),
        (
            OfficeRuntimeError::RoomStateTooLarge,
            StatusCode::PAYLOAD_TOO_LARGE,
            false,
        ),
        (
            OfficeRuntimeError::Asset(OfficeAssetError::TooLarge {
                byte_len: 100,
                limit: 50,
            }),
            StatusCode::PAYLOAD_TOO_LARGE,
            false,
        ),
        (
            OfficeRuntimeError::Asset(OfficeAssetError::BatchBudgetExceeded {
                total_bytes: 200,
                limit: 100,
            }),
            StatusCode::PAYLOAD_TOO_LARGE,
            false,
        ),
        (
            OfficeRuntimeError::InvalidRoomState("corrupt".to_owned()),
            StatusCode::INTERNAL_SERVER_ERROR,
            false,
        ),
        (
            OfficeRuntimeError::Asset(OfficeAssetError::HashMismatch {
                blob_ref,
                expected: sha.clone(),
                actual: Sha256Hex::digest(b"b"),
            }),
            StatusCode::INTERNAL_SERVER_ERROR,
            false,
        ),
        (
            OfficeRuntimeError::Backend("s3 down".to_owned()),
            StatusCode::INTERNAL_SERVER_ERROR,
            false,
        ),
        (
            OfficeRuntimeError::Word(word_core::WordError::CorruptState(
                "secret-internal-loro-detail".to_owned(),
            )),
            StatusCode::INTERNAL_SERVER_ERROR,
            false,
        ),
        (
            OfficeRuntimeError::Sheets(sheets_core::SheetsError::CorruptState(
                "secret-internal-sheets-detail".to_owned(),
            )),
            StatusCode::INTERNAL_SERVER_ERROR,
            false,
        ),
    ];

    for (err, expected_status, expect_retry_after) in cases {
        let resp = OfficeRuntimeRejection(err).into_response();
        assert_eq!(resp.status(), expected_status);
        assert_eq!(
            resp.headers().contains_key(header::RETRY_AFTER),
            expect_retry_after,
            "Retry-After header mismatch for status {expected_status}"
        );
        if expected_status == StatusCode::INTERNAL_SERVER_ERROR {
            let body = resp.into_body().collect().await.expect("body").to_bytes();
            let text = std::str::from_utf8(&body).expect("utf8");
            assert!(
                !text.contains("secret-internal") && !text.contains("s3 down"),
                "500 response leaked internal detail: {text}"
            );
        }
    }
}
