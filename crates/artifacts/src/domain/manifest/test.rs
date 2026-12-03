use std::collections::BTreeMap;

use super::*;
use crate::domain::models::RuntimeVersion;

fn page(files: &[(&str, FileSource)]) -> PageInput {
    PageInput {
        files: files
            .iter()
            .map(|(path, source)| ((*path).to_owned(), source.clone()))
            .collect::<BTreeMap<_, _>>(),
        scenes: Vec::new(),
        runtime: RuntimeVersion::V1,
        declares: Declares::default(),
        message: None,
    }
}

fn html() -> FileSource {
    FileSource::Bytes(b"<!doctype html><p>hi</p>".to_vec())
}

#[test]
fn a_version_needs_an_index_page() {
    let error = validate_page(&page(&[("about.html", html())])).unwrap_err();
    assert!(matches!(error, ArtifactError::InvalidPage(message) if message.contains("index.html")));

    validate_page(&page(&[("index.html", html())])).unwrap();
}

#[test]
fn paths_stay_inside_the_version_and_need_no_escaping() {
    for path in [
        "../index.html",
        "a/../index.html",
        "/index.html",
        "a//b.html",
        "./a.html",
        "a b.html",
        "a%2e.html",
        "a\\b.html",
        "__macro/runtime/1.js",
        "page.exe",
        "noextension",
    ] {
        assert!(validate_path(path).is_err(), "{path} should be refused");
    }
    for path in ["index.html", "css/site.css", "img/logo-2x.png", "a_b~c.js"] {
        validate_path(path).unwrap();
    }
}

#[test]
fn the_type_comes_from_the_extension() {
    assert_eq!(
        content_type_for("a/b.HTML"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(
        content_type_for("app.mjs"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(content_type_for("data.json"), Some("application/json"));
    assert_eq!(content_type_for("archive.zip"), None);
    assert!(is_html("scenes/empty.htm"));
    assert!(!is_html("app.js"));
}

#[test]
fn a_reused_file_names_a_real_hash() {
    let reused = FileSource::Stored {
        sha256: "not-a-hash".to_owned(),
    };
    assert!(validate_page(&page(&[("index.html", html()), ("a.js", reused)])).is_err());

    let reused = FileSource::Stored {
        sha256: "a".repeat(64),
    };
    validate_page(&page(&[("index.html", html()), ("a.js", reused)])).unwrap();
}

#[test]
fn a_file_over_the_limit_is_refused() {
    let large = FileSource::Bytes(vec![b'a'; (MAX_FILE_BYTES + 1) as usize]);
    assert!(validate_page(&page(&[("index.html", html()), ("big.js", large)])).is_err());
}

#[test]
fn scenes_open_html_files_of_the_version_under_unique_slugs() {
    let scene = |id: &str, path: &str| Scene {
        id: id.to_owned(),
        title: "Empty state".to_owned(),
        path: path.to_owned(),
    };
    let mut input = page(&[
        ("index.html", html()),
        ("empty.html", html()),
        ("a.js", html()),
    ]);

    input.scenes = vec![scene("empty", "empty.html")];
    validate_page(&input).unwrap();

    for scenes in [
        vec![scene("Empty", "empty.html")],
        vec![scene("-empty", "empty.html")],
        vec![scene("empty", "missing.html")],
        vec![scene("empty", "a.js")],
        vec![scene("empty", "empty.html"), scene("empty", "index.html")],
    ] {
        input.scenes = scenes;
        assert!(validate_page(&input).is_err(), "{:?}", input.scenes);
    }
}

#[test]
fn declarations_later_phases_enforce_are_refused_until_then() {
    let mut input = page(&[("index.html", html())]);

    input.declares = Declares {
        model_calls: true,
        ..Declares::default()
    };
    assert!(matches!(
        validate_page(&input),
        Err(ArtifactError::NotYetSupported(_))
    ));

    input.declares = Declares::default();
    input.declares.props.insert(
        "project".to_owned(),
        crate::domain::models::PropDeclaration::Entity {
            entity_type: "project".to_owned(),
        },
    );
    validate_page(&input).unwrap();
}

#[test]
fn a_database_is_declared_by_id_or_as_its_own() {
    let mut input = page(&[("index.html", html())]);

    for declared in [
        DatabaseDeclaration::Own(true),
        DatabaseDeclaration::Id(uuid::Uuid::nil()),
    ] {
        input.declares.database = Some(declared);
        validate_page(&input).unwrap();
    }

    input.declares.database = Some(DatabaseDeclaration::Own(false));
    assert!(matches!(
        validate_page(&input),
        Err(ArtifactError::InvalidPage(_))
    ));
}

#[test]
fn shared_reads_are_declared_by_name_and_saved_query() {
    let mut input = page(&[("index.html", html())]);
    let declaration = crate::domain::models::SharedReadDeclaration {
        saved_query: uuid::Uuid::nil(),
    };
    input
        .declares
        .shared
        .insert("quotas-2026".to_owned(), declaration.clone());
    validate_page(&input).unwrap();

    for name in ["", "Quotas", "quotas!", "a/b", &"q".repeat(65)] {
        input.declares.shared.clear();
        input
            .declares
            .shared
            .insert(name.to_owned(), declaration.clone());
        assert!(
            matches!(validate_page(&input), Err(ArtifactError::InvalidPage(_))),
            "{name:?}"
        );
    }

    input.declares.shared = (0..21)
        .map(|index| (format!("read{index}"), declaration.clone()))
        .collect();
    assert!(matches!(
        validate_page(&input),
        Err(ArtifactError::InvalidPage(_))
    ));
}

#[test]
fn connected_apps_are_declared_by_slug_up_to_ten() {
    let mut input = page(&[("index.html", html())]);
    input.declares.apps = ["stripe".to_owned(), "google_sheets".to_owned()].into();
    validate_page(&input).unwrap();

    for slug in ["", "Stripe", "stripe-v2", "a/b", &"s".repeat(65)] {
        input.declares.apps = [slug.to_owned()].into();
        assert!(
            matches!(validate_page(&input), Err(ArtifactError::InvalidPage(_))),
            "{slug:?}"
        );
    }

    input.declares.apps = (0..11).map(|index| format!("app{index}")).collect();
    assert!(matches!(
        validate_page(&input),
        Err(ArtifactError::InvalidPage(_))
    ));
}

#[test]
fn a_database_declaration_reads_true_or_an_id() {
    let own: Declares = serde_json::from_str(r#"{"database": true}"#).unwrap();
    assert_eq!(own.database, Some(DatabaseDeclaration::Own(true)));

    let id: Declares =
        serde_json::from_str(r#"{"database": "0190f5a0-0000-7000-8000-0000000000aa"}"#).unwrap();
    assert_eq!(
        id.database,
        Some(DatabaseDeclaration::Id(
            uuid::Uuid::parse_str("0190f5a0-0000-7000-8000-0000000000aa").unwrap()
        ))
    );

    let none: Declares = serde_json::from_str(r#"{"database": null}"#).unwrap();
    assert_eq!(none.database, None);
}
