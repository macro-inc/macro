use super::*;

#[test]
fn profile_links_are_stored_in_one_form() {
    for (typed, stored) in [
        ("linkedin.com/in/ada", "https://www.linkedin.com/in/ada"),
        (
            "https://www.linkedin.com/in/ada/",
            "https://www.linkedin.com/in/ada",
        ),
        (
            "http://LinkedIn.com/in/ada",
            "https://www.linkedin.com/in/ada",
        ),
        (
            "  www.linkedin.com/in/ada-l-123  ",
            "https://www.linkedin.com/in/ada-l-123",
        ),
        (
            "https://uk.linkedin.com/in/ada?trk=public#top",
            "https://www.linkedin.com/in/ada",
        ),
        (
            "linkedin.com/in/ada?next=https://example.net",
            "https://www.linkedin.com/in/ada",
        ),
        (
            "https://www.linkedin.com/in/ada?next=https://example.net",
            "https://www.linkedin.com/in/ada",
        ),
        (
            "https://www.linkedin.com/IN/ada/details/experience",
            "https://www.linkedin.com/in/ada",
        ),
        (
            "https://www.linkedin.com/in/jos%C3%A9",
            "https://www.linkedin.com/in/jos%C3%A9",
        ),
    ] {
        assert_eq!(
            linkedin_profile_url(typed).unwrap(),
            stored,
            "typed {typed:?}"
        );
    }
}

#[test]
fn links_that_are_not_profiles_are_refused() {
    for typed in [
        "",
        "   ",
        "ada",
        "linkedin.com",
        "linkedin.com/in/",
        "linkedin.com/company/acme",
        "linkedin.com/pub/ada",
        "example.net/in/ada",
        "example.net/in/ada?next=https://www.linkedin.com/in/ada",
        "notlinkedin.com/in/ada",
        "linkedin.com.example.net/in/ada",
        "ftp://linkedin.com/in/ada",
        "javascript:alert(1)",
    ] {
        assert!(
            matches!(
                linkedin_profile_url(typed),
                Err(CrmError::InvalidRequest(_))
            ),
            "typed {typed:?}"
        );
    }
    // Userinfo before the host: refused as it is typed, and never read as
    // the host it imitates.
    for typed in [
        concat!("https://user:pass", "@www.linkedin.com/in/ada"),
        concat!("https://www.linkedin.com", "@example.net/in/ada"),
    ] {
        assert!(linkedin_profile_url(typed).is_err(), "typed {typed:?}");
    }
    let long = format!("linkedin.com/in/{}", "a".repeat(MAX_LINKEDIN_URL_CHARS));
    assert!(linkedin_profile_url(&long).is_err());
}
