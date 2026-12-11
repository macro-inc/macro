use macro_user_id::cowlike::CowLike;

use super::*;
use import_notion_core::macro_cells::Person;

fn id(hex: char) -> NotionId {
    NotionId::parse(&hex.to_string().repeat(32)).unwrap()
}

fn item(import: u128, parent: Option<u128>, title: &str) -> WriteItem {
    WriteItem {
        dependency_of: Vec::new(),
        import_id: Uuid::from_u128(import),
        parent: parent.map(Uuid::from_u128),
        notion_id: id('a'),
        kind: ImportKind::Page,
        title: title.to_string(),
        decision: NotionDecision::Copy,
        task_fields: NotionTaskFields::default(),
        shared: false,
        shareable: true,
        already_imported: false,
    }
}

#[test]
fn every_page_above_a_written_object_becomes_a_folder_parents_first() {
    // Engineering > Q3 plan > Launch checklist, and a lone page.
    let items = vec![
        item(3, Some(2), "Launch checklist"),
        item(1, None, "Engineering"),
        item(2, Some(1), "Q3 plan"),
        item(4, None, "Scratchpad"),
    ];

    let layout = folder_layout(&items);

    assert_eq!(layout.folders, [Uuid::from_u128(1), Uuid::from_u128(2)]);

    let root = Uuid::from_u128(100);
    let folders: HashMap<Uuid, Uuid> = [
        (Uuid::from_u128(1), Uuid::from_u128(101)),
        (Uuid::from_u128(2), Uuid::from_u128(102)),
    ]
    .into_iter()
    .collect();
    let parents: HashMap<Uuid, Option<Uuid>> = items
        .iter()
        .map(|item| (item.import_id, item.parent))
        .collect();
    // A page with children goes in its own folder.
    assert_eq!(
        folder_for(&items[1], true, &folders, &parents, root),
        Uuid::from_u128(101)
    );
    // The folder itself sits in its parent's folder.
    assert_eq!(
        folder_for(&items[2], false, &folders, &parents, root),
        Uuid::from_u128(101)
    );
    assert_eq!(
        folder_for(&items[0], true, &folders, &parents, root),
        Uuid::from_u128(102)
    );
    assert_eq!(folder_for(&items[3], true, &folders, &parents, root), root);
}

#[test]
fn initial_notion_links_resolve_known_people_only() {
    let people: PeopleMap = [
        (
            id('4'),
            Person {
                email: Some("teo@acme.test".to_string()),
                macro_user: Some(
                    MacroUserIdStr::parse_from_str("macro|teo@acme.test")
                        .unwrap()
                        .into_owned(),
                ),
            },
        ),
        (
            id('5'),
            Person {
                email: Some("outsider@else.test".to_string()),
                macro_user: None,
            },
        ),
    ]
    .into();

    let links = notion_links(&people);
    assert!(links.pages.is_empty());
    assert_eq!(
        links.users.keys().collect::<Vec<_>>(),
        [&id('4')],
        "only people matched to a teammate become mentions"
    );
}

#[test]
fn page_folders_stop_short_of_the_folder_depth_limit() {
    // A chain from 1 down to 103: below "Notion" (depth 1) a page folder
    // sits one level deeper than its parent's, and the deepest must leave
    // room for a task or row-page folder inside it.
    let deepest = PAGE_FOLDER_LEVELS as u128 + 5;
    let items: Vec<_> = (1..=deepest)
        .map(|n| item(n, (n > 1).then(|| n - 1), &format!("Level {n}")))
        .collect();

    let layout = folder_layout(&items);

    // Level n is a folder at depth n + 1, so the last is one short of the
    // limit.
    let last = PAGE_FOLDER_LEVELS as u128;
    assert_eq!(last + 1, u128::from(FOLDER_DEPTH_LIMIT) - 1);
    assert_eq!(
        layout.folders,
        (1..=last).map(Uuid::from_u128).collect::<Vec<_>>()
    );
    // Only the top of the branch past the limit is reported.
    assert_eq!(layout.flattened, [Uuid::from_u128(last + 1)]);

    let root = Uuid::from_u128(1 << 64);
    let folders: HashMap<Uuid, Uuid> = layout
        .folders
        .iter()
        .map(|id| (*id, Uuid::from_u128(id.as_u128() | 1 << 65)))
        .collect();
    let parents: HashMap<Uuid, Option<Uuid>> = items
        .iter()
        .map(|item| (item.import_id, item.parent))
        .collect();
    // Pages past the limit, and their own pages, go in the deepest folder.
    let in_deepest = Uuid::from_u128(last | 1 << 65);
    for page in &items[last as usize..] {
        assert_eq!(folder_for(page, true, &folders, &parents, root), in_deepest);
    }
}

#[test]
fn a_branch_that_fits_keeps_every_folder() {
    let items: Vec<_> = (1..=PAGE_FOLDER_LEVELS as u128)
        .map(|n| item(n, (n > 1).then(|| n - 1), &format!("Level {n}")))
        .collect();

    let layout = folder_layout(&items);

    // The last page has nothing under it, so it is a document, not a folder.
    assert_eq!(layout.folders.len(), PAGE_FOLDER_LEVELS - 1);
    assert!(layout.flattened.is_empty());
}
