//! The client over Autodesk's documented answers. Every fixture under
//! `fixtures/` is built from the shapes on APS's reference pages, with
//! synthetic ids and names; none is a recording (see `fixtures/README.md`).

use super::*;
use crate::domain::{DEFAULT_API_BASE, SignedUrl};
use connectors::fake::{ApiCall, FakeConnection, FakeConnectors};
use connectors::{ApiResponse, Connectors};
use http::HeaderMap;
use std::collections::HashMap;
use std::sync::Mutex;

mod download;
mod failures;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

// The documented answers, one per fixture file.
const HUBS: &str = include_str!("fixtures/hubs.json");
const PROJECTS_PAGE_1: &str = include_str!("fixtures/projects_page_1.json");
const PROJECTS_PAGE_2: &str = include_str!("fixtures/projects_page_2.json");
const TOP_FOLDERS: &str = include_str!("fixtures/top_folders.json");
const TOP_FOLDERS_EMPTY: &str = include_str!("fixtures/top_folders_empty.json");
const TOP_FOLDERS_PROJECT_ROOT: &str = include_str!("fixtures/top_folders_project_root.json");
const CONTENTS_TOP_PAGE_0: &str = include_str!("fixtures/contents_top_page_0.json");
const CONTENTS_TOP_PAGE_1: &str = include_str!("fixtures/contents_top_page_1.json");
const CONTENTS_SUB: &str = include_str!("fixtures/contents_sub.json");
const CONTENTS_EMPTY: &str = include_str!("fixtures/contents_empty.json");
const SIGNED_COMPLETE: &str = include_str!("fixtures/signeds3download_complete.json");
const SIGNED_CHUNKED: &str = include_str!("fixtures/signeds3download_chunked.json");
const ERROR: &str = include_str!("fixtures/error.json");

const HUB: &str = "a.c3ludGhldGljLWh1Yi0x";
const PROJECT_1: &str = "a.c3ludGhldGljLXByb2plY3QtMQ";
const PROJECT_2: &str = "a.c3ludGhldGljLXByb2plY3QtMg";
const TOP: &str = "urn:adsk.wipprod:fs.folder:co.SyntheticTopFolder1";
const SUB: &str = "urn:adsk.wipprod:fs.folder:co.SyntheticSubFolder1";
const DEEP: &str = "urn:adsk.wipprod:fs.folder:co.SyntheticDeepFolder1";
const SIBLING: &str = "urn:adsk.wipprod:fs.folder:co.SyntheticSiblingFolder1";
/// Project two's `rootFolder` (`projects_page_2.json`).
const ROOT_2: &str = "urn:adsk.wipprod:fs.folder:co.SyntheticRootFolder2";

fn aps() -> ApiBase {
    ApiBase::from_override(None).unwrap()
}

fn answer(status: StatusCode, body: &str) -> ApiResponse {
    ApiResponse {
        status,
        headers: HeaderMap::new(),
        body: body.to_owned(),
    }
}

fn ok(body: &str) -> ApiResponse {
    answer(StatusCode::OK, body)
}

/// A folder's contents page path, as the client asks for it.
fn contents(project: &str, folder: &str, page: u32) -> String {
    format!(
        "/data/v1/projects/{project}/folders/{folder}/contents?page%5Bnumber%5D={page}&page%5Blimit%5D=50"
    )
}

/// Each request's path and query (under the base) and its answer, for the
/// whole synthetic account.
fn account() -> HashMap<String, String> {
    [
        ("/project/v1/hubs".to_owned(), HUBS),
        (format!("/project/v1/hubs/{HUB}/projects"), PROJECTS_PAGE_1),
        (
            format!("/project/v1/hubs/{HUB}/projects?page%5Bnumber%5D=1&page%5Blimit%5D=1"),
            PROJECTS_PAGE_2,
        ),
        (
            format!("/project/v1/hubs/{HUB}/projects/{PROJECT_1}/topFolders"),
            TOP_FOLDERS,
        ),
        (
            format!("/project/v1/hubs/{HUB}/projects/{PROJECT_2}/topFolders"),
            TOP_FOLDERS_EMPTY,
        ),
        (contents(PROJECT_1, TOP, 0), CONTENTS_TOP_PAGE_0),
        (contents(PROJECT_1, TOP, 1), CONTENTS_TOP_PAGE_1),
        (contents(PROJECT_1, SUB, 0), CONTENTS_SUB),
        (contents(PROJECT_1, DEEP, 0), CONTENTS_EMPTY),
        (contents(PROJECT_1, SIBLING, 0), CONTENTS_EMPTY),
    ]
    .into_iter()
    .map(|(path, body)| (path, body.to_owned()))
    .collect()
}

/// A stateless model of APS on `base`: each request is answered from
/// `routes` by its path and query; anything else, including a request to
/// another origin, is a 404.
fn serving(
    base: &str,
    routes: HashMap<String, String>,
) -> impl Fn(&ApiCall) -> ApiResponse + Send + Sync + 'static {
    let base = base.trim_end_matches('/').to_owned();
    move |call| {
        let body = call
            .url
            .strip_prefix(&base)
            .filter(|_| call.method == Method::GET)
            .and_then(|path| routes.get(path));
        match body {
            Some(body) => ok(body),
            None => answer(StatusCode::NOT_FOUND, ERROR),
        }
    }
}

/// The user's Autodesk connection through Macro Connect (which names no
/// vendor credential), answered by `respond`.
fn through_connect(
    respond: impl Fn(&ApiCall) -> ApiResponse + Send + Sync + 'static,
) -> FakeConnectors {
    FakeConnectors::new()
        .with_connect_app(AUTODESK_APP, true)
        .with_macro_connect_enabled(&user())
        .with_connection(
            &user(),
            FakeConnection::app(AUTODESK_APP).answering_with(respond),
        )
}

/// A fetch the client never expects to make.
struct NoDownloads;

#[async_trait]
impl SignedDownload for NoDownloads {
    async fn fetch(&self, _: &SignedUrl, _: u64) -> Result<Vec<u8>, FusionError> {
        panic!("nothing is downloaded")
    }
}

fn api(fake: &FakeConnectors, base: ApiBase) -> FusionApi<Connectors> {
    FusionApi::with_interval(
        Arc::new(fake.build()),
        base,
        Arc::new(NoDownloads),
        Duration::ZERO,
    )
}

fn folder(id: NodeId, parent: Option<NodeId>, name: &str) -> Folder {
    Folder {
        id,
        parent,
        name: name.into(),
    }
}

fn object(key: &str) -> Option<StorageObject> {
    Some(StorageObject {
        bucket: "wip.dm.prod".into(),
        object: key.into(),
    })
}

#[tokio::test(start_paused = true)]
async fn reads_a_whole_account_in_pre_order() {
    let fake = through_connect(serving(DEFAULT_API_BASE, account()));
    let seen = Mutex::new(Vec::new());

    let read = api(&fake, aps())
        .read(&user(), &|progress| seen.lock().unwrap().push(progress))
        .await
        .unwrap();
    let inventory = read.inventory;

    let hub = NodeId::Hub(HUB.into());
    let project = NodeId::Project(PROJECT_1.into());
    let top = NodeId::Folder(TOP.into());
    let sub = NodeId::Folder(SUB.into());
    assert_eq!(
        inventory.folders,
        [
            folder(hub.clone(), None, "Synthetic Hub"),
            folder(project.clone(), Some(hub.clone()), "Synthetic Project One"),
            folder(
                NodeId::Project(PROJECT_2.into()),
                Some(hub),
                "Synthetic Project Two"
            ),
            // The hidden top folder is skipped.
            folder(top.clone(), Some(project), "Synthetic Designs"),
            folder(sub.clone(), Some(top.clone()), "Synthetic Assemblies"),
            folder(
                NodeId::Folder(DEEP.into()),
                Some(sub.clone()),
                "Synthetic Fixtures"
            ),
            folder(
                NodeId::Folder(SIBLING.into()),
                Some(top.clone()),
                "Synthetic Archive"
            ),
        ]
    );
    assert_eq!(
        inventory.files,
        [
            // The tip (version 3), not the older version also included.
            FusionFile {
                item_id: "urn:adsk.wipprod:dm.lineage:SyntheticItemA".into(),
                folder: top.clone(),
                version_id: "urn:adsk.wipprod:fs.file:vf.SyntheticItemA?version=3".into(),
                version_number: Some(3),
                name: "Bracket.step".into(),
                file_type: Some("step".into()),
                size: Some(2048),
                storage: object("synthetic-a-v3.stp"),
            },
            // No display name or file type: its name, its object's extension.
            FusionFile {
                item_id: "urn:adsk.wipprod:dm.lineage:SyntheticItemB".into(),
                folder: top.clone(),
                version_id: "urn:adsk.wipprod:fs.file:vf.SyntheticItemB?version=1".into(),
                version_number: Some(1),
                name: "Plate".into(),
                file_type: Some("stl".into()),
                size: Some(4096),
                storage: object("folder/sub/synthetic-b.STL"),
            },
            // A Fusion design whose object key has no extension.
            FusionFile {
                item_id: "urn:adsk.wipprod:dm.lineage:SyntheticItemC".into(),
                folder: top,
                version_id: "urn:adsk.wipprod:fs.file:vf.SyntheticItemC?version=12".into(),
                version_number: Some(12),
                name: "Gearbox".into(),
                file_type: Some("f3d".into()),
                size: Some(3_500_000),
                storage: object("synthetic-c"),
            },
            // A drawing with no stored file: its name's extension.
            FusionFile {
                item_id: "urn:adsk.wipprod:dm.lineage:SyntheticItemF".into(),
                folder: sub.clone(),
                version_id: "urn:adsk.wipprod:fs.file:vf.SyntheticItemF?version=2".into(),
                version_number: Some(2),
                name: "Drawing.F2D".into(),
                file_type: Some("f2d".into()),
                size: None,
                storage: None,
            },
            FusionFile {
                item_id: "urn:adsk.wipprod:dm.lineage:SyntheticItemG".into(),
                folder: sub,
                version_id: "urn:adsk.wipprod:fs.file:vf.SyntheticItemG?version=1".into(),
                version_number: Some(1),
                name: "Notes".into(),
                file_type: None,
                size: None,
                storage: None,
            },
        ]
    );
    // Ids only, never names.
    assert_eq!(
        inventory.warnings,
        [
            "Fusion item urn:adsk.wipprod:dm.lineage:SyntheticItemE was skipped: its latest version was not in the answer.",
            "Fusion version urn:adsk.wipprod:fs.file:vf.SyntheticItemG?version=1 names storage that is not an OSS object, so it cannot be downloaded.",
        ]
    );

    // One report per page: two of projects, five of folder contents.
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.len(), 7);
    assert!(
        seen.windows(2)
            .all(|pair| pair[0].folders <= pair[1].folders && pair[0].files <= pair[1].files)
    );
    assert_eq!(
        seen.last(),
        Some(&ReadProgress {
            folders: 7,
            files: 5
        })
    );

    // Every request was a GET on Autodesk's API, and nothing was asked twice.
    let calls = fake.api_calls();
    assert_eq!(calls.len(), 10);
    let urls: HashSet<&str> = calls.iter().map(|call| call.url.as_str()).collect();
    assert_eq!(urls.len(), 10);
    for call in &calls {
        assert_eq!(call.method, Method::GET);
        assert!(
            call.url.starts_with("https://developer.api.autodesk.com/"),
            "{}",
            call.url
        );
        assert_eq!(call.body, None);
    }
}

/// A Fusion Team project lists one top folder: its own root folder, named
/// like the project. The root is the project, so what is in it sits in the
/// project and no folder of the project's name is read under it.
#[tokio::test(start_paused = true)]
async fn a_projects_root_folder_is_the_project_itself() {
    let mut routes = account();
    routes.insert(
        format!("/project/v1/hubs/{HUB}/projects/{PROJECT_1}/topFolders"),
        TOP_FOLDERS_EMPTY.to_owned(),
    );
    routes.insert(
        format!("/project/v1/hubs/{HUB}/projects/{PROJECT_2}/topFolders"),
        TOP_FOLDERS_PROJECT_ROOT.to_owned(),
    );
    routes.insert(contents(PROJECT_2, ROOT_2, 0), CONTENTS_SUB.to_owned());
    routes.insert(contents(PROJECT_2, DEEP, 0), CONTENTS_EMPTY.to_owned());
    let fake = through_connect(serving(DEFAULT_API_BASE, routes));

    let inventory = api(&fake, aps())
        .read(&user(), &|_| {})
        .await
        .unwrap()
        .inventory;

    let hub = NodeId::Hub(HUB.into());
    let project = NodeId::Project(PROJECT_2.into());
    assert_eq!(
        inventory.folders,
        [
            folder(hub.clone(), None, "Synthetic Hub"),
            folder(
                NodeId::Project(PROJECT_1.into()),
                Some(hub.clone()),
                "Synthetic Project One"
            ),
            folder(project.clone(), Some(hub), "Synthetic Project Two"),
            // The root's subfolder sits in the project.
            folder(
                NodeId::Folder(DEEP.into()),
                Some(project.clone()),
                "Synthetic Fixtures"
            ),
        ]
    );
    let placed: Vec<(&str, &NodeId)> = inventory
        .files
        .iter()
        .map(|file| (file.name.as_str(), &file.folder))
        .collect();
    assert_eq!(placed, [("Drawing.F2D", &project), ("Notes", &project)]);
}

#[tokio::test(start_paused = true)]
async fn reads_through_a_mock_base_on_its_origin_only() {
    const MOCK: &str = "http://127.0.0.1:4010";
    let mut routes = account();
    // The mock's next link is absolute, on its own origin.
    routes.insert(
        format!("/project/v1/hubs/{HUB}/projects"),
        PROJECTS_PAGE_1.replace(
            "\"/project/v1/hubs/a.c3ludGhldGljLWh1Yi0x/projects?page%5Bnumber%5D=1",
            "\"http://127.0.0.1:4010/project/v1/hubs/a.c3ludGhldGljLWh1Yi0x/projects?page%5Bnumber%5D=1",
        ),
    );
    let fake = through_connect(serving(MOCK, routes));

    let read = api(&fake, ApiBase::parse(MOCK).unwrap())
        .read(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(read.inventory.folders.len(), 7);
    assert_eq!(read.inventory.files.len(), 5);
    let calls = fake.api_calls();
    assert_eq!(calls.len(), 10);
    assert!(
        calls
            .iter()
            .all(|call| call.url.starts_with("http://127.0.0.1:4010/")),
        "{calls:?}"
    );
}

#[test]
fn every_read_is_a_fixed_get_with_each_id_one_segment() {
    let next = url::Url::parse(
        "https://developer.api.autodesk.com/project/v1/hubs/a.h/projects?page%5Bnumber%5D=1",
    )
    .unwrap();
    let storage = StorageObject {
        bucket: "wip.dm.prod".into(),
        object: "dir/sub/a b.f3d".into(),
    };
    let cases = [
        (
            FusionRead::Hubs,
            "https://developer.api.autodesk.com/project/v1/hubs",
        ),
        (
            FusionRead::Projects {
                hub: "b.h=",
                next: None,
            },
            "https://developer.api.autodesk.com/project/v1/hubs/b.h=/projects",
        ),
        (
            FusionRead::Projects {
                hub: "a.h",
                next: Some(&next),
            },
            "https://developer.api.autodesk.com/project/v1/hubs/a.h/projects?page%5Bnumber%5D=1",
        ),
        (
            FusionRead::TopFolders {
                hub: "b.h",
                project: "b.p",
            },
            "https://developer.api.autodesk.com/project/v1/hubs/b.h/projects/b.p/topFolders",
        ),
        (
            FusionRead::Contents {
                project: "b.p",
                folder: "urn:adsk.wipprod:fs.folder:co.x?version=1/y",
                page: 3,
            },
            "https://developer.api.autodesk.com/data/v1/projects/b.p/folders/urn:adsk.wipprod:fs.folder:co.x%3Fversion=1%2Fy/contents?page%5Bnumber%5D=3&page%5Blimit%5D=50",
        ),
        (
            FusionRead::SignedDownload { storage: &storage },
            "https://developer.api.autodesk.com/oss/v2/buckets/wip.dm.prod/objects/dir%2Fsub%2Fa%20b.f3d/signeds3download?minutesExpiration=10",
        ),
    ];

    for (read, expected) in cases {
        assert_eq!(read.url(&aps()).as_str(), expected, "{}", read.name());
    }
}

#[tokio::test(start_paused = true)]
async fn a_reads_connection_check_holds_until_the_connection_goes() {
    let fake = through_connect(serving(DEFAULT_API_BASE, account()));
    let read = api(&fake, aps()).read(&user(), &|_| {}).await.unwrap();

    read.connection.still_current().await.unwrap();

    // Macro Connect names no vendor credential, so a switch to another
    // Autodesk account through it cannot be told apart.
    fake.accounts().switch(&user(), AUTODESK_APP, "another");
    read.connection.still_current().await.unwrap();

    fake.accounts().disable(&user(), AUTODESK_APP);
    assert_eq!(
        read.connection.still_current().await,
        Err(FusionError::NotConnected)
    );
}

#[tokio::test]
async fn connected_says_whether_the_user_has_autodesk() {
    let connected = through_connect(serving(DEFAULT_API_BASE, HashMap::new()));
    let without = FakeConnectors::new().with_connect_app(AUTODESK_APP, true);

    assert_eq!(api(&connected, aps()).connected(&user()).await, Ok(true));
    assert_eq!(api(&without, aps()).connected(&user()).await, Ok(false));
    assert!(connected.api_calls().is_empty());
}
