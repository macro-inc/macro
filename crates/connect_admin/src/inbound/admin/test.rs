use axum::http::{HeaderMap, HeaderValue};

use super::*;

#[test]
fn only_the_operator_address_may_sign_in() {
    for (input, expected) in [
        ("connect@macro.com", "connect@macro.com"),
        ("CONNECT@MACRO.COM", "connect@macro.com"),
        (" connect@macro.com ", "connect@macro.com"),
    ] {
        assert_eq!(allowed_email(input).as_deref(), Some(expected), "{input}");
    }
    let too_long = "a".repeat(300);
    let long_local = format!("{}@macro.com", "a".repeat(300));
    let long_domain = format!("a@{}.macro.com", "a".repeat(300));
    for input in [
        "a@macro.com",
        "someone.else@macro.com",
        "connect+tag@macro.com",
        "first.last@macro.com",
        "connect@macro.com.evil.example",
        OPERATOR_EMAIL.replace('@', "@sub.").as_str(),
        "connect@evil.example",
        "<connect@macro.com>",
        "a@macro.com.evil.example",
        "a@evil.example",
        OPERATOR_EMAIL.replace("connect@", "a@sub.").as_str(),
        OPERATOR_EMAIL
            .replace("connect@", "a@")
            .replace(".com", ".co")
            .as_str(),
        "a@macro.com.",
        "\"a@b\"@macro.com",
        "\"a\"@macro.com",
        "a@b@macro.com",
        "Name <a@macro.com>",
        "<a@macro.com>",
        " <a@macro.com>",
        "a@macro.com>",
        "a@macro.com\n",
        "\na@macro.com",
        "a@macro.com \n",
        "\ta@macro.com",
        "a @macro.com",
        "a\r\nBcc: b@evil.example@macro.com",
        "a@evil.example,b@macro.com",
        "a%evil.com@macro.com",
        "a!b@macro.com",
        "\u{e9}@macro.com",
        "a@[1.2.3.4]",
        "a@macro\u{2024}com",
        "@macro.com",
        "a@",
        "macro.com",
        "",
        " ",
        too_long.as_str(),
        long_local.as_str(),
        long_domain.as_str(),
    ] {
        assert_eq!(allowed_email(input), None, "{input:?}");
    }
}

#[test]
fn codes_come_from_the_unambiguous_alphabet() {
    for _ in 0..200 {
        let code = new_code();
        assert_eq!(code.len(), CODE_LENGTH);
        assert!(
            code.bytes()
                .all(|byte| CODE_ALPHABET.contains(&byte) && !b"ILOU".contains(&byte)),
            "{code}"
        );
    }
    assert_eq!(normalize_code(" abcd-2345 "), "ABCD2345");
}

#[test]
fn client_ip_is_the_last_forwarded_entry() {
    let bucket = |values: &[&str]| {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append("x-forwarded-for", HeaderValue::from_str(value).unwrap());
        }
        client_ip_bucket(&headers)
    };
    assert_eq!(bucket(&["1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["6.6.6.6, 1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["6.6.6.6", "1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["2001:db8::1"]), "ip:2001:db8::1");
    assert_eq!(bucket(&[]), "ip:unknown");
    assert_eq!(bucket(&["1.1.1.1, nonsense"]), "ip:unknown");
}
