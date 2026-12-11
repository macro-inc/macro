use super::*;
use crate::models::{ConnectStep, ConnectorKey};
use crate::serving::SourceState;
use crate::source::{
    ApiTraits, ConnectRequest, ConnectionChange, Finish, Finished, Provider, Registered, Removal,
    RemoveMode, Source, SourceConnection, SourceInfo, UserId,
};
use futures::executor::block_on;
use rootcause::{Report, report};
use std::sync::Mutex;

const DIRECT: SourceId = SourceId::new("direct");
const HOSTED: SourceId = SourceId::new("hosted");
const BROKER: SourceId = SourceId::new("broker");
const UNREGISTERED: SourceId = SourceId::new("unregistered");

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn source_app(id: &str) -> SourceAppId {
    SourceAppId::parse(id).unwrap()
}

fn endpoint(name: &str) -> EndpointName {
    EndpointName::parse(name).unwrap()
}

fn row(integration: &str, source: SourceId) -> IntegrationRow {
    IntegrationRow::healthy(app(integration), source, source_app(integration))
}

/// A source whose own catalog lists fixed apps with fixed endpoints; the
/// write path asks it nothing else.
struct Listing {
    id: SourceId,
    apps: Vec<SourceApp>,
}

#[async_trait::async_trait]
impl Source<()> for Listing {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: self.id,
            provider: Provider {
                key: "test",
                name: "Test",
                third_party: false,
            },
            api: ApiTraits::default(),
        }
    }

    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        Ok(self.apps.clone())
    }

    async fn connections(&self, _user: &UserId) -> Result<Vec<SourceConnection<()>>, Report> {
        Err(report!("not used by the write path"))
    }

    async fn connect(&self, _request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        Err(report!("not used by the write path"))
    }

    async fn finish(&self, _finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        Err(report!("not used by the write path"))
    }

    async fn update(
        &self,
        _user: &UserId,
        _key: &ConnectorKey,
        _change: &ConnectionChange,
    ) -> Result<(), Report> {
        Err(report!("not used by the write path"))
    }

    async fn remove(
        &self,
        _user: &UserId,
        _key: &ConnectorKey,
        _mode: RemoveMode,
    ) -> Result<Removal, Report> {
        Err(report!("not used by the write path"))
    }
}

fn listing(id: SourceId, apps: &[(&str, &[&str])]) -> Registered<()> {
    Registered::new(Arc::new(Listing {
        id,
        apps: apps
            .iter()
            .map(|(app, endpoints)| {
                SourceApp::new(
                    source_app(app),
                    endpoints.iter().map(|name| endpoint(name)),
                    crate::serving::fixture::icon(app),
                )
            })
            .collect(),
    }))
}

/// Records every change it is asked to write.
#[derive(Default)]
struct Recorder(Mutex<Vec<(CatalogChange, String, String)>>);

#[async_trait::async_trait]
impl CatalogWriter for Recorder {
    async fn write(
        &self,
        change: CatalogChange,
        _checked: Option<&CatalogTable>,
        set_by: &str,
        reason: &str,
    ) -> Result<(), rootcause::Report> {
        self.0
            .lock()
            .unwrap()
            .push((change, set_by.to_owned(), reason.to_owned()));
        Ok(())
    }
}

/// A writer that always finds the tables changed under the change.
struct Raced;

#[async_trait::async_trait]
impl CatalogWriter for Raced {
    async fn write(
        &self,
        _change: CatalogChange,
        _checked: Option<&CatalogTable>,
        _set_by: &str,
        _reason: &str,
    ) -> Result<(), rootcause::Report> {
        Err(Report::new(CatalogChanged).into_dynamic())
    }
}

fn note() -> ChangeNote {
    ChangeNote {
        set_by: "operator".to_owned(),
        reason: "testing".to_owned(),
    }
}

type Admin = CatalogAdmin<(), Arc<CatalogTable>>;

/// Three sources: `direct` lists Linear's MCP server, `hosted` Linear's API
/// and MCP, Google with its Drive product, and `broker` Linear's API.
fn admin_over(
    sources: Vec<Registered<()>>,
    writer: Arc<dyn CatalogWriter>,
    rows: Vec<IntegrationRow>,
) -> Admin {
    let table = CatalogTable::new(
        [DIRECT, HOSTED, BROKER]
            .into_iter()
            .map(SourceState::healthy),
        rows,
    )
    .unwrap();
    CatalogAdmin::new(
        Arc::new(SourceSet::new(sources).unwrap()),
        writer,
        Arc::new(table),
    )
}

fn sources() -> Vec<Registered<()>> {
    vec![
        listing(DIRECT, &[("linear", &["mcp"]), ("notion", &["mcp"])]),
        listing(
            HOSTED,
            &[
                ("linear", &["api", "mcp"]),
                ("google", &["api"]),
                ("google/drive", &["drive"]),
                ("google/docs", &["docs"]),
            ],
        ),
        listing(BROKER, &[("linear", &["api"])]),
    ]
}

fn admin(rows: Vec<IntegrationRow>) -> (Admin, Arc<Recorder>) {
    let writer = Arc::new(Recorder::default());
    let admin = admin_over(
        sources(),
        Arc::clone(&writer) as Arc<dyn CatalogWriter>,
        rows,
    );
    (admin, writer)
}

fn written(writer: &Recorder) -> Vec<CatalogChange> {
    writer
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|(change, _, _)| change.clone())
        .collect()
}

/// The rows of the one change written.
fn only_rows(writer: &Recorder) -> Vec<IntegrationRow> {
    match written(writer).as_slice() {
        [CatalogChange::Rows { rows, .. }] => rows.clone(),
        other => panic!("one rows change: {other:?}"),
    }
}

fn target(source: SourceId, source_app_id: &str) -> MoveTarget {
    MoveTarget {
        source,
        source_app: source_app(source_app_id),
        part_of: None,
        endpoints: BTreeMap::new(),
        user_copy: None,
    }
}

fn drive(status: ServingStatus) -> IntegrationRow {
    IntegrationRow::healthy(app("google_drive"), HOSTED, source_app("google/drive"))
        .part_of(app("google"))
        .with_status(status)
}

#[test]
fn moving_an_app_off_its_api_is_refused() {
    // The hosted source serves Linear's API to importers; the vendor's MCP
    // server does not provide it.
    let (admin, writer) = admin(vec![
        row("linear", HOSTED),
        row("linear", DIRECT).with_status(ServingStatus::Deprecating),
    ]);

    let error = block_on(admin.move_integration(&app("linear"), target(DIRECT, "linear"), &note()))
        .unwrap_err();

    match error {
        CatalogAdminError::MissingEndpoints {
            integration,
            on,
            previous,
            missing,
        } => {
            assert_eq!(integration, app("linear"));
            assert_eq!(on, DIRECT);
            assert_eq!(previous, HOSTED);
            assert_eq!(missing, BTreeSet::from([endpoint("api")]));
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(written(&writer).is_empty());
}

#[test]
fn a_move_deprecates_the_old_row_then_adds_the_new_one() {
    let (admin, writer) = admin(vec![row("linear", BROKER)]);

    block_on(admin.move_integration(
        &app("linear"),
        MoveTarget {
            user_copy: Some("  Reconnect Linear to keep it working.  ".to_owned()),
            ..target(HOSTED, "linear")
        },
        &note(),
    ))
    .unwrap();

    let rows = only_rows(&writer);
    let shape: Vec<(SourceId, ServingStatus, Option<&str>)> = rows
        .iter()
        .map(|row| (row.source, row.status, row.user_copy.as_deref()))
        .collect();
    assert_eq!(
        shape,
        vec![
            (
                BROKER,
                ServingStatus::Deprecating,
                Some("Reconnect Linear to keep it working.")
            ),
            (HOSTED, ServingStatus::Healthy, None),
        ]
    );
    assert_eq!(rows[1].status_set_by, "operator");
}

#[test]
fn a_move_gives_an_unserved_integration_its_serving_row() {
    // Listed unavailable: only a deprecated row.
    let (admin, writer) = admin(vec![
        row("linear", BROKER).with_status(ServingStatus::Deprecated),
    ]);

    block_on(admin.move_integration(&app("linear"), target(HOSTED, "linear"), &note())).unwrap();

    let rows = only_rows(&writer);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].source, rows[0].status),
        (HOSTED, ServingStatus::Healthy)
    );
}

#[test]
fn moving_where_it_already_serves_is_refused() {
    let (admin, writer) = admin(vec![row("linear", HOSTED)]);

    let error = block_on(admin.move_integration(&app("linear"), target(HOSTED, "linear"), &note()))
        .unwrap_err();

    assert!(
        matches!(error, CatalogAdminError::BadRequest(_)),
        "{error:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn a_renamed_endpoint_counts_as_provided() {
    // Linear's API through the broker; the vendor's server names it `mcp`
    // only, but the row renames Macro's `api` onto it.
    let (admin, writer) = admin(vec![row("linear", BROKER)]);
    let mut renamed = target(DIRECT, "linear");
    renamed.endpoints.insert(endpoint("api"), "mcp".to_owned());

    block_on(admin.move_integration(&app("linear"), renamed, &note())).unwrap();

    assert_eq!(written(&writer).len(), 1);
}

#[test]
fn a_serving_row_its_source_does_not_list_is_refused() {
    let (admin, writer) = admin(vec![]);

    let error = block_on(admin.put_rows(vec![row("asana", HOSTED)], &note())).unwrap_err();

    assert!(
        matches!(&error, CatalogAdminError::NotListed { on, source_app: listed } if *on == HOSTED && listed.as_str() == "asana"),
        "{error:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn a_row_that_no_longer_serves_may_name_an_app_its_source_dropped() {
    let (admin, writer) = admin(vec![
        row("asana", BROKER).with_status(ServingStatus::Deprecating),
    ]);

    block_on(admin.put_rows(
        vec![row("asana", BROKER).with_status(ServingStatus::Deprecated)],
        &note(),
    ))
    .unwrap();

    assert_eq!(written(&writer).len(), 1);
}

#[test]
fn a_source_this_process_does_not_register_is_refused() {
    let (admin, writer) = admin(vec![]);

    assert!(matches!(
        admin.source("unregistered"),
        Err(CatalogAdminError::UnknownSource(_))
    ));
    assert_eq!(admin.source("hosted").unwrap(), HOSTED);
    let error = block_on(admin.put_rows(vec![row("linear", UNREGISTERED)], &note())).unwrap_err();
    assert!(
        matches!(error, CatalogAdminError::UnknownSource(_)),
        "{error:?}"
    );
    let error = block_on(admin.set_source(UNREGISTERED, ServingStatus::Degraded, None, &note()))
        .unwrap_err();
    assert!(
        matches!(error, CatalogAdminError::UnknownSource(_)),
        "{error:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn two_serving_rows_of_one_integration_are_refused() {
    let (admin, writer) = admin(vec![row("linear", HOSTED)]);

    let error = block_on(admin.put_rows(vec![row("linear", BROKER)], &note())).unwrap_err();

    assert!(
        matches!(
            error,
            CatalogAdminError::Invalid(CatalogInvalid::TwoServing { .. })
        ),
        "{error:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn a_degraded_row_may_keep_serving() {
    let (admin, writer) = admin(vec![row("linear", HOSTED)]);

    block_on(admin.put_rows(
        vec![row("linear", HOSTED).with_status(ServingStatus::Degraded)],
        &note(),
    ))
    .unwrap();

    assert_eq!(written(&writer).len(), 1);
}

#[test]
fn a_product_serves_only_while_its_parent_does() {
    let (admin, writer) = admin(vec![
        row("google", HOSTED).with_status(ServingStatus::Deprecating),
        drive(ServingStatus::Deprecating),
    ]);

    let error = block_on(admin.put_rows(vec![drive(ServingStatus::Healthy)], &note())).unwrap_err();
    assert!(
        matches!(error, CatalogAdminError::PartOfNotServing { .. }),
        "{error:?}"
    );

    // Parent and product in one change, parent first.
    block_on(admin.put_rows(
        vec![row("google", HOSTED), drive(ServingStatus::Healthy)],
        &note(),
    ))
    .unwrap();
    assert_eq!(written(&writer).len(), 1);
}

#[test]
fn deprecating_a_parent_under_a_serving_product_is_refused() {
    let (admin, writer) = admin(vec![row("google", HOSTED), drive(ServingStatus::Healthy)]);

    let error = block_on(admin.put_rows(
        vec![row("google", HOSTED).with_status(ServingStatus::Deprecating)],
        &note(),
    ))
    .unwrap_err();

    assert!(
        matches!(&error, CatalogAdminError::PartOfNotServing { integration, .. } if *integration == app("google_drive")),
        "{error:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn a_product_of_a_product_is_refused() {
    let (admin, writer) = admin(vec![row("google", HOSTED), drive(ServingStatus::Healthy)]);
    let docs = IntegrationRow::healthy(app("google_docs"), HOSTED, source_app("google/docs"))
        .part_of(app("google_drive"));

    let error = block_on(admin.put_rows(vec![docs], &note())).unwrap_err();

    assert!(
        matches!(error, CatalogAdminError::NestedPartOf { .. }),
        "{error:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn a_product_of_an_integration_with_no_row_on_its_source_is_refused() {
    let (admin, writer) = admin(vec![]);

    let error = block_on(admin.put_rows(vec![drive(ServingStatus::Healthy)], &note())).unwrap_err();

    assert!(
        matches!(
            error,
            CatalogAdminError::Invalid(CatalogInvalid::PartOfMissing { .. })
        ),
        "{error:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn a_move_keeps_the_target_part_of() {
    let (admin, writer) = admin(vec![
        row("google", HOSTED),
        IntegrationRow::healthy(app("google_drive"), BROKER, source_app("linear"))
            .with_status(ServingStatus::Deprecating),
    ]);

    block_on(admin.move_integration(
        &app("google_drive"),
        MoveTarget {
            part_of: Some(app("google")),
            ..target(HOSTED, "google/drive")
        },
        &note(),
    ))
    .unwrap();

    let rows = only_rows(&writer);
    assert_eq!(rows.last().unwrap().part_of, Some(app("google")));
}

#[test]
fn a_change_says_who_and_why() {
    let (admin, writer) = admin(vec![]);
    let anonymous = ChangeNote {
        set_by: " ".to_owned(),
        reason: "outage".to_owned(),
    };

    let error =
        block_on(admin.set_source(BROKER, ServingStatus::Degraded, None, &anonymous)).unwrap_err();
    assert!(matches!(error, CatalogAdminError::BadRequest(_)));

    block_on(admin.set_source(
        BROKER,
        ServingStatus::Degraded,
        Some("   ".to_owned()),
        &note(),
    ))
    .unwrap();
    assert_eq!(
        written(&writer),
        vec![CatalogChange::SourceStatus {
            source: BROKER,
            status: ServingStatus::Degraded,
            user_copy: None,
        }]
    );
}

#[test]
fn what_a_row_provides_follows_its_renames() {
    let listed = SourceApp::new(
        source_app("google/drive"),
        [endpoint("api"), endpoint("drive")],
        crate::serving::fixture::icon("drive"),
    );
    let mut row = drive(ServingStatus::Healthy);

    assert_eq!(
        provided(&row, Some(&listed)),
        BTreeSet::from([endpoint("api"), endpoint("drive")])
    );
    row.endpoints
        .insert(EndpointName::mcp(), "drive".to_owned());
    assert_eq!(
        provided(&row, Some(&listed)),
        BTreeSet::from([endpoint("api"), endpoint("drive"), EndpointName::mcp()])
    );
    assert!(provided(&row, None).is_empty());
}

#[test]
fn a_change_holds_a_bounded_number_of_rows() {
    let (admin, writer) = admin(vec![]);
    let rows = (0..=MAX_ROWS_PER_CHANGE)
        .map(|n| row(&format!("app_{n}"), HOSTED))
        .collect();

    let error = block_on(admin.put_rows(rows, &note())).unwrap_err();

    assert!(matches!(error, CatalogAdminError::BadRequest(_)));
    assert!(written(&writer).is_empty());
}

#[test]
fn a_change_raced_by_another_is_refused_as_changed() {
    let admin = admin_over(sources(), Arc::new(Raced), vec![row("linear", HOSTED)]);

    let error = block_on(admin.put_rows(
        vec![row("linear", HOSTED).with_status(ServingStatus::Degraded)],
        &note(),
    ))
    .unwrap_err();

    assert!(matches!(error, CatalogAdminError::Changed), "{error:?}");
}

fn names(name: &str, description: Option<&str>) -> AppNames {
    AppNames {
        name: name.to_owned(),
        description: description.map(str::to_owned),
        icon: None,
    }
}

#[test]
fn an_app_is_named_trimmed_with_a_blank_description_dropped() {
    let (admin, writer) = admin(vec![row("google", HOSTED)]);

    block_on(admin.put_app(
        &app("google"),
        names("  Google Drive, Docs & Sheets ", Some("   ")),
        &note(),
    ))
    .unwrap();

    let changes = written(&writer);
    let [CatalogChange::App(named)] = changes.as_slice() else {
        panic!("one app change: {changes:?}");
    };
    assert_eq!(named.id, app("google"));
    assert_eq!(named.name, "Google Drive, Docs & Sheets");
    assert_eq!(named.description, None);
    assert_eq!(named.set_by, "operator");
}

#[test]
fn an_app_needs_a_name_and_a_note() {
    let (admin, writer) = admin(vec![row("google", HOSTED)]);

    let blank = block_on(admin.put_app(&app("google"), names(" ", None), &note()));
    assert!(
        matches!(blank, Err(CatalogAdminError::BadRequest(_))),
        "{blank:?}"
    );
    let unexplained = block_on(admin.put_app(
        &app("google"),
        names("Google", None),
        &ChangeNote {
            set_by: "operator".to_owned(),
            reason: " ".to_owned(),
        },
    ));
    assert!(
        matches!(unexplained, Err(CatalogAdminError::BadRequest(_))),
        "{unexplained:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn a_product_is_never_named() {
    let (admin, writer) = admin(vec![row("google", HOSTED), drive(ServingStatus::Healthy)]);

    let refused = block_on(admin.put_app(&app("google_drive"), names("Drive", None), &note()));

    assert!(
        matches!(
            &refused,
            Err(CatalogAdminError::AppIsPartOf { integration, part_of })
                if *integration == app("google_drive") && *part_of == app("google")
        ),
        "{refused:?}"
    );
    assert!(written(&writer).is_empty());
}

#[test]
fn naming_an_app_another_change_raced_is_refused_as_changed() {
    let admin = admin_over(sources(), Arc::new(Raced), vec![row("google", HOSTED)]);

    let raced = block_on(admin.put_app(&app("google"), names("Google", None), &note()));

    assert!(
        matches!(raced, Err(CatalogAdminError::Changed)),
        "{raced:?}"
    );
}

/// Connections reference `integration_apps`: a change putting rows for an
/// integration the catalog names nowhere names it (by its id where its
/// source has no name), never a product, and never one already named.
#[test]
fn putting_an_unnamed_integration_names_it() {
    let writer = Arc::new(Recorder::default());
    let table = CatalogTable::new(
        [DIRECT, HOSTED, BROKER]
            .into_iter()
            .map(SourceState::healthy),
        vec![row("linear", HOSTED)],
    )
    .unwrap()
    .with_apps([IntegrationApp::named(app("linear"), "Linear")]);
    let admin: Admin = CatalogAdmin::new(
        Arc::new(SourceSet::new(sources()).unwrap()),
        Arc::clone(&writer) as Arc<dyn CatalogWriter>,
        Arc::new(table),
    );

    block_on(admin.put_rows(
        vec![
            row("linear", BROKER).with_status(ServingStatus::Deprecating),
            IntegrationRow::healthy(app("google"), HOSTED, source_app("google")),
            drive(ServingStatus::Healthy),
        ],
        &note(),
    ))
    .unwrap();

    let changes = written(&writer);
    let [CatalogChange::Rows { new_apps, .. }] = changes.as_slice() else {
        panic!("one rows change");
    };
    let named: Vec<(&str, &str, &str)> = new_apps
        .iter()
        .map(|named| {
            (
                named.id.as_str(),
                named.name.as_str(),
                named.set_by.as_str(),
            )
        })
        .collect();
    assert_eq!(named, [("google", "google", "operator")]);
}
