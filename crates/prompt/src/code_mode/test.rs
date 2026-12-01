use super::*;

/// The views line is the one generative UI replaces, so a prompt that drops
/// or rewords it would silently keep today's line for everyone.
#[test]
fn generative_ui_replaces_the_views_line_of_every_code_mode_prompt() {
    assert!(INSTRUCTIONS.contains(VIEWS));
    let session = crate::CODE_MODE_SESSION_TOOL_USE_PROMPT.to_string();
    let generative = with_generative_ui(&session);
    assert_ne!(generative, session);
    assert!(!generative.contains(VIEWS));
    assert!(generative.contains(GENERATIVE_UI_VIEWS));
    assert_eq!(
        generative.replacen(GENERATIVE_UI_VIEWS, VIEWS, 1),
        session,
        "only the views line changes"
    );
}
