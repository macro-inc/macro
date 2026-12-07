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
