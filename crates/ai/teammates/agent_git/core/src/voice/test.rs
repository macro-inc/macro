use super::*;

#[test]
fn only_aura_two_models_parse() {
    let model = VoiceModel::parse("aura-2-thalia-en").unwrap();
    assert_eq!((model.voice(), model.language()), ("thalia", "en"));
    for invalid in [
        "",
        "aura-2-",
        "aura-2-thalia",
        "aura-2-thalia-eng",
        "aura-2-Thalia-en",
        "aura-2-tha1ia-en",
        "aura-1-thalia-en",
        "aura-2-thalia-en\n",
        &format!("aura-2-{}-en", "a".repeat(100)),
    ] {
        assert_eq!(
            VoiceModel::parse(invalid),
            Err(InvalidVoiceModel),
            "{invalid:?}"
        );
    }
}

#[test]
fn the_file_round_trips_and_refuses_invalid_models() {
    let config = VoiceConfig {
        model: VoiceModel::parse("aura-2-arcas-en").unwrap(),
    };
    let contents = config.to_file_contents().unwrap();
    assert_eq!(contents, "{\n  \"model\": \"aura-2-arcas-en\"\n}\n");
    assert_eq!(
        serde_json::from_str::<VoiceConfig>(&contents).unwrap(),
        config
    );
    assert!(serde_json::from_str::<VoiceConfig>(r#"{"model":"../../etc"}"#).is_err());
}

#[test]
fn choose_default_voice_prefers_english_voices_and_uses_picker() {
    let celeste = VoiceModel::parse("aura-2-celeste-es").unwrap();
    let arcas = VoiceModel::parse("aura-2-arcas-en").unwrap();
    let orion = VoiceModel::parse("aura-2-orion-en").unwrap();
    let thalia = VoiceModel::parse("aura-2-thalia-en").unwrap();
    let catalog = vec![
        celeste.clone(),
        arcas.clone(),
        orion.clone(),
        thalia.clone(),
    ];

    assert_eq!(
        choose_default_voice(&catalog, |len| {
            assert_eq!(len, 3);
            0
        }),
        Some(arcas)
    );
    assert_eq!(choose_default_voice(&catalog, |_| 1), Some(orion));
    assert_eq!(choose_default_voice(&catalog, |_| 2), Some(thalia));
    // Out-of-range index wraps safely without panicking.
    assert_eq!(
        choose_default_voice(&catalog, |_| 5),
        Some(VoiceModel::parse("aura-2-thalia-en").unwrap())
    );
}

#[test]
fn choose_default_voice_falls_back_to_any_language_or_none_when_empty() {
    let celeste = VoiceModel::parse("aura-2-celeste-es").unwrap();
    let julius = VoiceModel::parse("aura-2-julius-de").unwrap();

    assert_eq!(
        choose_default_voice(&[celeste, julius.clone()], |len| {
            assert_eq!(len, 2);
            1
        }),
        Some(julius)
    );
    assert_eq!(
        choose_default_voice(&[], |_| unreachable!("picker not called for empty catalog")),
        None
    );
}
