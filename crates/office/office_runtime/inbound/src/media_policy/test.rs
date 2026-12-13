use opc_core::ContentType;

use super::{AssetResponsePolicy, resolve_asset_response_policy};

#[test]
fn allows_safe_raster_images_and_audio_video_inline_and_strips_parameters() {
    for raw in [
        "image/png",
        "IMAGE/PNG; charset=binary",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/bmp",
        "image/avif",
        "image/x-icon",
        "audio/mpeg",
        "audio/mp4",
        "audio/wav",
        "audio/ogg",
        "video/mp4",
        "video/webm",
    ] {
        let ct = ContentType::parse(raw).expect("valid ct");
        let policy = resolve_asset_response_policy(&ct);
        assert_eq!(policy.content_disposition, "inline", "raw={raw}");
        assert_eq!(
            policy.content_type,
            ct.media_type().to_ascii_lowercase(),
            "must emit canonical parameter-free MIME type for {raw}"
        );
    }
}

#[test]
fn forces_svg_html_pdf_fonts_ole_and_unknown_types_to_octet_stream_attachment() {
    for dangerous in [
        "image/svg+xml",
        "IMAGE/SVG+XML",
        "image/svg+xml; charset=utf-8",
        "text/html",
        "application/xhtml+xml",
        "text/javascript",
        "application/javascript",
        "application/pdf",
        "font/ttf",
        "font/woff2",
        "image/x-emf",
        "image/x-wmf",
        "application/vnd.openxmlformats-officedocument.oleObject",
        "application/octet-stream",
        "text/xml",
    ] {
        let ct = ContentType::parse(dangerous).expect("valid ct");
        assert_eq!(
            resolve_asset_response_policy(&ct),
            AssetResponsePolicy {
                content_type: "application/octet-stream",
                content_disposition: "attachment",
            },
            "dangerous type {dangerous} MUST be forced to octet-stream + attachment"
        );
    }
}
