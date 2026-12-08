use super::*;
use crate::testing::{InMemoryAgentSessionRepo, RecordingRealtime, test_agent_session};

const PROJECT: &str = "0199c0a8-7d3e-7c1a-9b5e-3f2a1c4d5e6f";
const OTHER_PROJECT: &str = "0199c0a8-7d3e-7c1a-9b5e-3f2a1c4d5e70";
const HIDDEN: &str = "0199c0a8-7d3e-7c1a-9b5e-3f2a1c4d5e72";
const TASK: &str = "0199c0a8-7d3e-7c1a-9b5e-3f2a1c4d5e73";

/// `PROJECT` and `OTHER_PROJECT` are visible; every other project is hidden or missing.
struct FakeDirectory;

impl ProjectDirectory for FakeDirectory {
    async fn project(
        &self,
        _viewer: &MacroUserIdStr<'static>,
        project: ProjectId,
    ) -> Result<ProjectFacts> {
        let id = project.as_uuid().to_string();
        match id.as_str() {
            PROJECT | OTHER_PROJECT => Ok(ProjectFacts {
                id: project,
                name: format!("Project {}", &id[34..]),
            }),
            _ => Err(SessionProjectError::ProjectNotFound),
        }
    }
}

/// Session projects stored on the in-memory session store's sessions.
#[derive(Clone)]
struct InMemorySessionProjects {
    sessions: InMemoryAgentSessionRepo,
}

impl SessionProjectRepo for InMemorySessionProjects {
    async fn set_project(
        &self,
        session: AgentSessionId,
        owner: &MacroUserIdStr<'static>,
        project: ProjectId,
    ) -> Result<bool, AgentSessionError> {
        let mut stored = self.sessions.get(session).await?;
        if !stored.owner_id.is_user(owner) {
            return Err(AgentSessionError::Forbidden);
        }
        let changed = stored.project_id != Some(project.as_uuid());
        stored.project_id = Some(project.as_uuid());
        self.sessions.insert_session(stored);
        Ok(changed)
    }
}

struct Harness {
    sessions: InMemoryAgentSessionRepo,
    realtime: RecordingRealtime,
    projects: SessionProjectService<
        InMemoryAgentSessionRepo,
        InMemorySessionProjects,
        FakeDirectory,
        RecordingRealtime,
    >,
}

fn harness(realtime: RecordingRealtime) -> Harness {
    let sessions = InMemoryAgentSessionRepo::new();
    let projects = SessionProjectService::new(
        sessions.clone(),
        InMemorySessionProjects {
            sessions: sessions.clone(),
        },
        FakeDirectory,
        realtime.clone(),
        "https://macro.com/",
    );
    Harness {
        sessions,
        realtime,
        projects,
    }
}

fn seeded(harness: &Harness) -> crate::model::AgentSession {
    let mut session = test_agent_session(AgentSessionId::new());
    session.task_id = Some(TASK.to_owned());
    harness.sessions.insert_session(session.clone());
    session
}

async fn stored_project(harness: &Harness, session: AgentSessionId) -> Option<Uuid> {
    harness.sessions.get(session).await.unwrap().project_id
}

#[test]
fn parses_project_ids_and_links() {
    let expected = ProjectId(Uuid::parse_str(PROJECT).unwrap());
    for input in [
        PROJECT.to_owned(),
        format!("  {}  ", PROJECT.to_uppercase()),
        format!("https://macro.com/app/initiative/{PROJECT}"),
        format!("https://dev.macro.com/app/initiative/{PROJECT}/?tab=activity#top"),
        format!("http://localhost:3000/app/tasks/projects/{PROJECT}/overview"),
        format!("https://macro.com/app/tasks/projects/{PROJECT}"),
    ] {
        assert_eq!(ProjectId::parse(&input).unwrap(), expected, "{input}");
    }
    for invalid in [
        "",
        "MACRO-42",
        "not-a-project",
        &format!("https://macro.com/app/task/{PROJECT}"),
        &format!("https://macro.com/app/project/{PROJECT}"),
        &format!("https://macro.com/app/initiative/{PROJECT}/a/b"),
        &format!("{PROJECT}x"),
    ] {
        assert!(
            matches!(
                ProjectId::parse(invalid),
                Err(SessionProjectError::InvalidProjectReference)
            ),
            "{invalid}"
        );
    }
}

#[tokio::test]
async fn links_a_project_and_answers_its_link_and_mention() {
    let harness = harness(RecordingRealtime::new());
    let session = seeded(&harness);

    let linked = harness
        .projects
        .link_project(
            session.id,
            session.owner_user().unwrap(),
            &format!("https://macro.com/app/initiative/{PROJECT}"),
        )
        .await
        .unwrap();

    assert_eq!(
        linked,
        LinkedProject {
            project_id: Uuid::parse_str(PROJECT).unwrap(),
            name: "Project 6f".to_owned(),
            url: format!("https://macro.com/app/initiative/{PROJECT}"),
            mention: format!(
                r#"<m-document-mention>{{"documentId":"{PROJECT}","blockName":"initiative","documentName":"Project 6f","blockParams":{{}},"collapsed":false}}</m-document-mention>"#
            ),
        }
    );
    assert_eq!(
        stored_project(&harness, session.id).await,
        Some(Uuid::parse_str(PROJECT).unwrap())
    );
}

#[tokio::test]
async fn relinking_replaces_the_project_keeps_the_task_and_publishes_only_changes() {
    let harness = harness(RecordingRealtime::new());
    let session = seeded(&harness);
    let owner = session.owner_user().unwrap();

    harness
        .projects
        .link_project(session.id, owner, PROJECT)
        .await
        .unwrap();
    assert_eq!(harness.realtime.updated(), [session.id]);

    harness
        .projects
        .link_project(session.id, owner, PROJECT)
        .await
        .unwrap();
    assert_eq!(harness.realtime.updated(), [session.id]);

    harness
        .projects
        .link_project(session.id, owner, OTHER_PROJECT)
        .await
        .unwrap();
    assert_eq!(harness.realtime.updated(), [session.id, session.id]);

    let stored = harness.sessions.get(session.id).await.unwrap();
    assert_eq!(
        stored.project_id,
        Some(Uuid::parse_str(OTHER_PROJECT).unwrap())
    );
    assert_eq!(stored.task_id.as_deref(), Some(TASK));
}

#[tokio::test]
async fn links_the_project_when_the_session_update_cannot_be_published() {
    let harness = harness(RecordingRealtime::down());
    let session = seeded(&harness);

    harness
        .projects
        .link_project(session.id, session.owner_user().unwrap(), PROJECT)
        .await
        .unwrap();

    assert_eq!(
        stored_project(&harness, session.id).await,
        Some(Uuid::parse_str(PROJECT).unwrap())
    );
}

#[tokio::test]
async fn refuses_another_owner_a_hidden_project_and_a_bad_reference() {
    let harness = harness(RecordingRealtime::new());
    let session = seeded(&harness);
    let owner = session.owner_user().unwrap();
    let other = MacroUserIdStr::try_from_email("other@example.com").unwrap();

    assert!(matches!(
        harness
            .projects
            .link_project(session.id, &other, PROJECT)
            .await,
        Err(SessionProjectError::Session(AgentSessionError::Forbidden))
    ));
    assert!(matches!(
        harness
            .projects
            .link_project(session.id, owner, HIDDEN)
            .await,
        Err(SessionProjectError::ProjectNotFound)
    ));
    assert!(matches!(
        harness
            .projects
            .link_project(session.id, owner, "MACRO-42")
            .await,
        Err(SessionProjectError::InvalidProjectReference)
    ));
    assert_eq!(stored_project(&harness, session.id).await, None);
    assert!(harness.realtime.updated().is_empty());
}
