use super::*;

#[test]
fn fails_when_the_references_render_nothing() {
    let root = std::env::temp_dir().join(format!("pptx-score-empty-refs-{}", std::process::id()));
    let corpus = root.join("corpus");
    let refs = root.join("refs");
    std::fs::create_dir_all(corpus.join("generated")).unwrap();
    std::fs::create_dir_all(&refs).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/generated/size-a4-portrait.pptx"),
        corpus.join("generated/size-a4-portrait.pptx"),
    )
    .unwrap();

    let check = Args {
        corpus: Some(corpus.clone()),
        refs: Some(refs.clone()),
        out: None,
        only: Vec::new(),
        update: false,
        accept_regressions: false,
        tolerance: 0.005,
        jobs: Some(1),
    };
    assert!(!run(&check).unwrap());

    let update = Args {
        corpus: Some(corpus.clone()),
        refs: Some(refs.clone()),
        out: None,
        only: Vec::new(),
        update: true,
        accept_regressions: false,
        tolerance: 0.005,
        jobs: Some(1),
    };
    assert!(!run(&update).unwrap());
    assert!(!corpus.join("baseline.json").exists());

    let missing = Args {
        corpus: Some(corpus.clone()),
        refs: Some(root.join("no-such-dir")),
        out: None,
        only: Vec::new(),
        update: false,
        accept_regressions: false,
        tolerance: 0.005,
        jobs: Some(1),
    };
    assert!(run(&missing).is_err());

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn passes_when_every_slide_has_a_reference() {
    let root = std::env::temp_dir().join(format!("pptx-score-full-refs-{}", std::process::id()));
    let corpus = root.join("corpus");
    let refs = root.join("refs");
    std::fs::create_dir_all(corpus.join("generated")).unwrap();
    std::fs::create_dir_all(refs.join("size-a4-portrait")).unwrap();
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/generated/size-a4-portrait.pptx"),
    )
    .unwrap();
    std::fs::write(corpus.join("generated/size-a4-portrait.pptx"), &bytes).unwrap();
    let mut pres = Presentation::open(bytes).unwrap();
    for i in 0..pres.slides().len() {
        let png = pres
            .render_slide(i, 960, FontDb::global())
            .unwrap()
            .to_png();
        std::fs::write(
            refs.join(format!("size-a4-portrait/slide-{:03}.png", i + 1)),
            png,
        )
        .unwrap();
    }

    let record = Args {
        corpus: Some(corpus.clone()),
        refs: Some(refs.clone()),
        out: None,
        only: Vec::new(),
        update: true,
        accept_regressions: false,
        tolerance: 0.005,
        jobs: Some(1),
    };
    assert!(run(&record).unwrap());

    let check = Args {
        corpus: Some(corpus.clone()),
        refs: Some(refs.clone()),
        out: None,
        only: Vec::new(),
        update: false,
        accept_regressions: false,
        tolerance: 0.005,
        jobs: Some(1),
    };
    assert!(run(&check).unwrap());

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn refuses_to_update_from_an_incomplete_reference_set() {
    let root = std::env::temp_dir().join(format!("pptx-score-partial-refs-{}", std::process::id()));
    let corpus = root.join("corpus");
    let refs = root.join("refs");
    std::fs::create_dir_all(corpus.join("generated")).unwrap();
    std::fs::create_dir_all(refs.join("size-a4-portrait")).unwrap();
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/generated/size-a4-portrait.pptx"),
    )
    .unwrap();
    std::fs::write(corpus.join("generated/size-a4-portrait.pptx"), &bytes).unwrap();
    // A reference for the first slide only.
    let mut pres = Presentation::open(bytes).unwrap();
    let png = pres
        .render_slide(0, 960, FontDb::global())
        .unwrap()
        .to_png();
    std::fs::write(refs.join("size-a4-portrait/slide-001.png"), png).unwrap();

    let update = Args {
        corpus: Some(corpus.clone()),
        refs: Some(refs.clone()),
        out: None,
        only: Vec::new(),
        update: true,
        accept_regressions: false,
        tolerance: 0.005,
        jobs: Some(1),
    };
    assert!(!run(&update).unwrap());
    assert!(!corpus.join("baseline.json").exists());

    std::fs::remove_dir_all(&root).unwrap();
}
