
use super::*;

#[test]
fn an_image_is_cached_per_viewer_and_per_session() {
    let response = ImageResponse(GithubPullRequestImage {
        content_type: "image/png",
        bytes: b"\x89PNG".to_vec(),
    })
    .into_response();

    let headers = response.headers();
    assert_eq!(headers[header::CACHE_CONTROL], "private, max-age=86400");
    assert_eq!(headers[header::VARY], "Cookie, Authorization");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
}
