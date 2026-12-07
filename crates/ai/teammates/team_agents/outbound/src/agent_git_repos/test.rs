use super::*;

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ada-1@example.com".to_owned()).unwrap()
}

#[test]
fn the_clone_url_is_the_agents_repo_under_the_base() {
    let base = AgentGitServiceUrl::from_static("https://dev-gateway.macro.com/agent-git");
    assert_eq!(
        clone_url(&base, &agent()).unwrap(),
        format!(
            "https://dev-gateway.macro.com/agent-git/{}.git",
            agent().as_ref()
        )
    );
}

#[test]
fn a_loopback_or_credentialed_base_is_refused() {
    for base in [
        "http://localhost:8111",
        "http://127.0.0.1:8111",
        "https://user:pass@git.example.com",
        "https://git.example.com/?token=1",
    ] {
        assert!(
            clone_url(&AgentGitServiceUrl::from_static(base), &agent()).is_err(),
            "{base} must be refused"
        );
    }
}

fn seed() -> PersonaSeed {
    PersonaSeed {
        creator_id: None,
        name: "Sam Rivera".to_owned(),
        job_description: "Runs vendor relations.".to_owned(),
        personality: "Dry, direct, kind.".to_owned(),
        voice: None,
        portrait: None,
    }
}

/// agent_git's internal API on a loopback port, answering every ensure with
/// `status` and recording each request's token.
async fn agent_git_answering(
    status: axum::http::StatusCode,
) -> (AgentGitRepos, Arc<std::sync::Mutex<Vec<serde_json::Value>>>) {
    let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = requests.clone();
    let app = axum::Router::new().route(
        "/internal/repos/ensure",
        axum::routing::post(move |axum::Json(body): axum::Json<serde_json::Value>| {
            let recorded = recorded.clone();
            async move {
                let answer = serde_json::json!({
                    "agentUserId": body["agentUserId"],
                    "token": body["token"],
                    "cloneUrl": "https://git.example.com/agent.git",
                });
                recorded.lock().unwrap().push(body);
                (status, axum::Json(answer))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = AgentGitClient::new(format!("http://{address}"), "internal".to_owned()).unwrap();
    (AgentGitRepos::new(client), requests)
}

#[tokio::test]
async fn seeding_ensures_the_repo_under_a_token_nobody_keeps() {
    let (repos, requests) = agent_git_answering(axum::http::StatusCode::OK).await;

    repos.seed(&agent(), Uuid::nil(), &seed()).await.unwrap();
    repos.seed(&agent(), Uuid::nil(), &seed()).await.unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["agentUserId"], agent().as_ref());
    assert_eq!(requests[0]["seed"]["name"], "Sam Rivera");
    // Each seed sends a fresh throwaway token, so no seed can stand in for
    // the one enrollment issues.
    assert_ne!(requests[0]["token"], requests[1]["token"]);
}

#[tokio::test]
async fn a_seed_agent_git_refuses_is_a_repo_unavailable_error() {
    // An existing repo refuses the throwaway token (401).
    let (repos, _) = agent_git_answering(axum::http::StatusCode::UNAUTHORIZED).await;

    let seeded = repos.seed(&agent(), Uuid::nil(), &seed()).await;

    assert!(
        matches!(seeded, Err(TeamAgentError::RepoUnavailable(_))),
        "{seeded:?}"
    );
}
