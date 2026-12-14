use super::*;

const ATTACHMENT: &str = "e219d3e6-d2cd-4222-8f04-9838f84db1a3";

fn attachment() -> GithubAttachmentId {
    GithubAttachmentId::parse(&format!(
        "https://github.com/user-attachments/assets/{ATTACHMENT}"
    ))
    .unwrap()
}

#[test]
fn every_url_github_writes_for_an_attachment_names_it() {
    for url in [
        "https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3",
        "https://github.com/macro/app/assets/50156/e219d3e6-d2cd-4222-8f04-9838f84db1a3",
        "https://private-user-images.githubusercontent.com/50156/670603650-e219d3e6-d2cd-4222-8f04-9838f84db1a3.png?jwt=expired",
        "https://github.com/user-attachments/assets/E219D3E6-D2CD-4222-8F04-9838F84DB1A3",
    ] {
        assert_eq!(GithubAttachmentId::parse(url), Some(attachment()), "{url}");
    }
    assert_eq!(attachment().to_string(), ATTACHMENT);
}

#[test]
fn other_urls_name_no_attachment() {
    for url in [
        "http://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3",
        "https://github.com.evil.example/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3",
        "https://github.com:8443/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3",
        "https://github.com/user-attachments/assets/not-a-uuid",
        "https://github.com/user-attachments/files/e219d3e6-d2cd-4222-8f04-9838f84db1a3",
        "https://raw.githubusercontent.com/macro/app/main/e219d3e6-d2cd-4222-8f04-9838f84db1a3.png",
        "https://private-user-images.githubusercontent.com/50156/e219d3e6-d2cd-4222-8f04-9838f84db1a3.png",
        "https://example.com/e219d3e6-d2cd-4222-8f04-9838f84db1a3.png",
        "not a url",
    ] {
        assert_eq!(GithubAttachmentId::parse(url), None, "{url}");
    }
}

#[test]
fn the_signed_url_is_the_image_source_github_rendered_for_the_attachment() {
    let html = concat!(
        r#"<p><a href="https://private-user-images.githubusercontent.com/50156/1-e219d3e6-d2cd-4222-8f04-9838f84db1a3.png?jwt=link">"#,
        r#"<img src="https://private-user-images.githubusercontent.com/50156/2-00000000-0000-4000-8000-000000000000.png?jwt=other" alt="other"></a>"#,
        r#"<img width="1408" alt="shot" src="https://private-user-images.githubusercontent.com/50156/670603650-e219d3e6-d2cd-4222-8f04-9838f84db1a3.png?jwt=signed&amp;size=1"></p>"#,
    );

    assert_eq!(
        signed_attachment_url(html, attachment()).as_deref(),
        Some(
            "https://private-user-images.githubusercontent.com/50156/670603650-e219d3e6-d2cd-4222-8f04-9838f84db1a3.png?jwt=signed&size=1"
        )
    );
}

#[test]
fn a_source_on_another_host_is_never_the_signed_url() {
    let html = r#"<img src="https://evil.example/50156/1-e219d3e6-d2cd-4222-8f04-9838f84db1a3.png"><img src="https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3">"#;

    assert_eq!(signed_attachment_url(html, attachment()), None);
}

#[test]
fn every_link_github_writes_for_a_repository_file_names_it() {
    let sha = "30b01023e4660b9c7db0354069d722ebd16050fc";
    for (url, git_ref, path) in [
        (
            "https://github.com/macro-inc/app/raw/30b01023e4660b9c7db0354069d722ebd16050fc/1294/shot.png",
            sha,
            "1294/shot.png",
        ),
        (
            "https://github.com/macro-inc/app/blob/main/docs/shot%20one.png?raw=true",
            "main",
            "docs/shot%20one.png",
        ),
        (
            "https://raw.githubusercontent.com/macro-inc/app/v1.2.0/shot.gif",
            "v1.2.0",
            "shot.gif",
        ),
        (
            "https://raw.githubusercontent.com/macro-inc/app/refs/heads/pr-assets/shot.webp",
            "pr-assets",
            "shot.webp",
        ),
        (
            "https://github.com/macro-inc/app/raw/refs/tags/v1/shot.png#top",
            "v1",
            "shot.png",
        ),
    ] {
        let file = GithubRepositoryFile::parse(url).unwrap_or_else(|| panic!("{url}"));
        assert_eq!(file.repository.to_string(), "macro-inc/app", "{url}");
        assert_eq!(file.git_ref, git_ref, "{url}");
        assert_eq!(file.path, path, "{url}");
    }
}

#[test]
fn other_urls_name_no_repository_file() {
    for url in [
        "http://github.com/macro-inc/app/raw/main/shot.png",
        "https://github.com:8443/macro-inc/app/raw/main/shot.png",
        "https://github.com.evil.example/macro-inc/app/raw/main/shot.png",
        "https://raw.githubusercontent.com.evil.example/macro-inc/app/main/shot.png",
        "https://github.com/macro-inc/app/tree/main/shots",
        "https://github.com/macro-inc/app/raw/main",
        "https://github.com/macro-inc/app/raw/main/",
        "https://raw.githubusercontent.com/macro-inc/app/main",
        "https://raw.githubusercontent.com/macro-inc/app/refs/heads/main",
        "https://github.com/macro-inc/app/raw/ma%26in/shot.png",
        "https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3",
        "not a url",
    ] {
        assert_eq!(GithubRepositoryFile::parse(url), None, "{url}");
    }
}

#[test]
fn a_repository_file_is_served_only_as_a_raster_image_its_extension_names() {
    let image_type = |path: &str| {
        GithubRepositoryFile::parse(&format!("https://github.com/o/r/raw/main/{path}"))
            .unwrap()
            .image_type()
    };
    assert_eq!(image_type("a.png"), Some("image/png"));
    assert_eq!(image_type("a.JPEG"), Some("image/jpeg"));
    assert_eq!(image_type("a.jpg"), Some("image/jpeg"));
    assert_eq!(image_type("a.gif"), Some("image/gif"));
    assert_eq!(image_type("a.webp"), Some("image/webp"));
    assert_eq!(image_type("a.svg"), None);
    assert_eq!(image_type("a.html"), None);
    assert_eq!(image_type("png"), None);
}
