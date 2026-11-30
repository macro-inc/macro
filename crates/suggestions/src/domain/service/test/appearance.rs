//! Appearance: the icon and colour a session picks for a suggestion.

use model_entity::{AppearanceColor, AppearanceIcon, EntityAppearance};

use super::*;

fn look(name: &str, color: AppearanceColor) -> EntityAppearance {
    EntityAppearance {
        icon: Some(AppearanceIcon::Macro {
            name: name.to_owned(),
        }),
        color: Some(color),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_session_picks_a_suggestions_icon_and_colour_and_it_stays_until_changed(pool: PgPool) {
    let h = harness(pool, true).await;
    let session = h.session(OWNER, "suggestions").await;
    let mut request = prompt_suggestion("quotes:compare", "Compare the supplier quotes");
    request.appearance = Some(look("receipt", AppearanceColor::Green));
    let created = h.suggest(session, request).await;
    assert!(created.ok, "{:?}", created.problems);
    let created = created.suggestion.unwrap();
    assert_eq!(
        created.appearance,
        Some(look("receipt", AppearanceColor::Green))
    );

    // Suggesting the key again without one keeps it.
    let again = h
        .suggest(
            session,
            prompt_suggestion("quotes:compare", "Pick the cheapest supplier"),
        )
        .await
        .suggestion
        .unwrap();
    assert_eq!(again.appearance, created.appearance);

    let rewritten = h
        .service
        .rewrite(
            &principal(OWNER),
            Some(session),
            created.id,
            RewriteSuggestion {
                appearance: Some(look("scales", AppearanceColor::Blue)),
                reason: "It is about comparing prices".to_owned(),
                ..RewriteSuggestion::default()
            },
        )
        .await
        .unwrap();
    assert!(rewritten.ok, "{:?}", rewritten.problems);
    let feed = h
        .service
        .feed(&user(OWNER), SuggestionCaller::User, None, None)
        .await
        .unwrap();
    assert_eq!(
        feed.suggestions[0].appearance,
        Some(look("scales", AppearanceColor::Blue))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_suggestions_icon_is_one_of_macros_never_an_emoji(pool: PgPool) {
    let h = harness(pool, true).await;
    let session = h.session(OWNER, "suggestions").await;
    let mut unknown = prompt_suggestion("quotes:compare", "Compare the supplier quotes");
    unknown.appearance = Some(look("not-an-icon", AppearanceColor::Red));
    let refused = h.suggest(session, unknown).await;
    assert!(!refused.ok);
    assert!(
        refused.problems[0].contains("not a Macro icon") && refused.problems[0].contains("receipt"),
        "{:?}",
        refused.problems
    );

    let mut emoji = prompt_suggestion("quotes:compare", "Compare the supplier quotes");
    emoji.appearance = Some(EntityAppearance {
        icon: Some(AppearanceIcon::Emoji {
            value: "💸".to_owned(),
        }),
        color: None,
    });
    let refused = h.suggest(session, emoji).await;
    assert!(!refused.ok);
    assert!(
        refused.problems[0].contains("never an emoji"),
        "{:?}",
        refused.problems
    );

    let suggestion = h
        .suggest(
            session,
            prompt_suggestion("quotes:compare", "Compare the supplier quotes"),
        )
        .await
        .suggestion
        .unwrap();
    assert_eq!(suggestion.appearance, None);
    let rewritten = h
        .service
        .rewrite(
            &principal(OWNER),
            Some(session),
            suggestion.id,
            RewriteSuggestion {
                appearance: Some(look("not-an-icon", AppearanceColor::Red)),
                reason: "A look".to_owned(),
                ..RewriteSuggestion::default()
            },
        )
        .await
        .unwrap();
    assert!(!rewritten.ok);
}
