use super::*;

#[test]
fn each_choice_goes_to_its_own_page() {
    assert_eq!(
        SignInMethod::Google.upstream_login(true),
        Some(UpstreamLogin::Google)
    );
    assert_eq!(
        SignInMethod::Microsoft.upstream_login(true),
        Some(UpstreamLogin::Microsoft)
    );
    assert_eq!(
        SignInMethod::Login.upstream_login(true),
        Some(UpstreamLogin::LoginPage)
    );
}

#[test]
fn email_stays_with_the_broker() {
    assert_eq!(SignInMethod::Email.upstream_login(true), None);
    assert_eq!(SignInMethod::Email.upstream_login(false), None);
}

#[test]
fn microsoft_without_a_provider_lands_on_the_login_page() {
    assert_eq!(
        SignInMethod::Microsoft.upstream_login(false),
        Some(UpstreamLogin::LoginPage)
    );
    assert_eq!(
        SignInMethod::Google.upstream_login(false),
        Some(UpstreamLogin::Google)
    );
}

#[test]
fn the_choice_reads_from_the_query() {
    let method: SignInMethod =
        serde_json::from_str("\"microsoft\"").expect("microsoft is a sign-in method");
    assert_eq!(method, SignInMethod::Microsoft);
    assert_eq!(method.to_string(), "microsoft");
}

#[test]
fn microsoft_sign_in_is_off_until_switched_on() {
    let switch = MicrosoftSignIn::default();
    assert!(!switch.enabled());
    assert!(!switch.set(true));
    assert!(switch.clone().enabled(), "clones share the switch");
    assert!(switch.set(false));
    assert!(!switch.enabled());
}

#[test]
fn an_upstream_login_names_its_page_without_the_address() {
    let sso = UpstreamLogin::Sso {
        idp_id: "idp",
        email: "user@example.com",
    };
    assert_eq!(<&str>::from(sso), "sso");
    assert_eq!(<&str>::from(UpstreamLogin::LoginPage), "login_page");
    assert_eq!(<&str>::from(UpstreamLogin::Microsoft), "microsoft");
}
