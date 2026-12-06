use super::*;

const KEY_ARN: &str = "arn:aws:kms:us-east-1:111122223333:key/1234abcd-12ab-34cd-56ef-1234567890ab";

#[test]
fn all_three_values_configure_the_provider() {
    assert_eq!(
        openbao_settings(
            "https://openbao-dev.macro-internal.com",
            "macro-dev-passwords",
            KEY_ARN,
            false,
        ),
        Ok(OpenBaoSettings {
            address: "https://openbao-dev.macro-internal.com",
            issuer: "macro-dev-passwords",
            key: KmsKeyId::parse(KEY_ARN, false).expect("key ARN"),
        })
    );
}

#[test]
fn an_alias_is_refused_outside_local_stacks() {
    assert_eq!(
        openbao_settings(
            "https://openbao-dev.macro-internal.com",
            "macro-dev-passwords",
            "alias/passwords-jwt-dev",
            false,
        ),
        Err(KmsKeyIdError::NotKeyArn)
    );
    assert!(
        openbao_settings(
            "http://openbao:8200",
            "macro-local-passwords",
            "alias/macro-local-passwords-jwt",
            true,
        )
        .is_ok()
    );
}
