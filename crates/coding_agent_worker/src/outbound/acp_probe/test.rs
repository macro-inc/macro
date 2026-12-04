use super::*;
use agent_client_protocol::Agent;
use agent_client_protocol::schema::v1::{
    InitializeResponse, NewSessionResponse, SessionConfigOption, SessionConfigSelectOption,
    SessionConfigValueId, SessionId,
};

fn model_options(current: &str) -> Vec<SessionConfigOption> {
    vec![SessionConfigOption::select(
        "model",
        "Model",
        SessionConfigValueId::new(current),
        vec![
            SessionConfigSelectOption::new(SessionConfigValueId::new("fast"), "Fast"),
            SessionConfigSelectOption::new(SessionConfigValueId::new("good"), "Good"),
        ],
    )]
}

#[tokio::test]
async fn connected_probe_initializes_and_opens_without_prompting() {
    let (client_channel, agent_channel) = Channel::duplex();
    let agent = tokio::spawn(
        Agent
            .builder()
            .on_receive_request(
                async |request: InitializeRequest, responder, _connection| {
                    responder.respond(InitializeResponse::new(request.protocol_version))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async |_: NewSessionRequest, responder, _connection| {
                    responder.respond(
                        NewSessionResponse::new(SessionId::new("probe"))
                            .config_options(model_options("fast")),
                    )
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(agent_channel),
    );

    let options = probe_channel(
        client_channel,
        Path::new("/workspace"),
        Duration::from_secs(1),
    )
    .await
    .expect("probe should complete");

    assert_eq!(options, model_options("fast"));
    agent.abort();
}

#[tokio::test]
async fn connected_probe_is_bounded() {
    let (client_channel, _silent_peer) = Channel::duplex();

    let error = probe_channel(
        client_channel,
        Path::new("/workspace"),
        Duration::from_millis(10),
    )
    .await
    .expect_err("silent peer should time out");

    assert!(matches!(error, ProbeError::Timeout(_)));
}

/// Spawn an agent that answers `session/new` only after `startup`, as a
/// heavy agent does while it loads its plugins on a slow machine.
fn slow_agent(startup: Duration) -> (Channel, tokio::task::JoinHandle<()>) {
    let (client_channel, agent_channel) = Channel::duplex();
    let agent = tokio::spawn(async move {
        let _ = Agent
            .builder()
            .on_receive_request(
                async |request: InitializeRequest, responder, _connection| {
                    responder.respond(InitializeResponse::new(request.protocol_version))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |_: NewSessionRequest, responder, _connection| {
                    tokio::time::sleep(startup).await;
                    responder.respond(
                        NewSessionResponse::new(SessionId::new("probe"))
                            .config_options(model_options("fast")),
                    )
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(agent_channel)
            .await;
    });
    (client_channel, agent)
}

#[tokio::test(start_paused = true)]
async fn an_agent_slower_than_the_old_ten_second_deadline_still_reports_its_models() {
    // A cold `hermes acp` took 9.2 s to answer on half a server core, and
    // longer on a NAS: past the ten seconds the probe used to allow.
    let startup = Duration::from_secs(20);

    let (client_channel, agent) = slow_agent(startup);
    let error = probe_channel(
        client_channel,
        Path::new("/workspace"),
        Duration::from_secs(10),
    )
    .await
    .expect_err("ten seconds is too short for this agent");
    assert!(matches!(error, ProbeError::Timeout(_)), "got {error:?}");
    agent.abort();

    let (client_channel, agent) = slow_agent(startup);
    let options = probe_channel(
        client_channel,
        Path::new("/workspace"),
        agent_runtime_protocol::domain::connection::MODEL_PROBE_TIMEOUT,
    )
    .await
    .expect("the runtime's probe deadline covers a slow agent's startup");
    assert_eq!(options, model_options("fast"));
    agent.abort();
}

#[tokio::test]
async fn subprocess_probe_uses_configured_command_arguments_and_cwd() {
    let cwd = tempfile::tempdir().expect("temporary cwd");
    let script = r#"
import json, os, sys
initialize = json.loads(sys.stdin.readline())
print(json.dumps({"jsonrpc":"2.0","id":initialize["id"],"result":{
  "protocolVersion":1,"agentCapabilities":{}
}}), flush=True)
opening = json.loads(sys.stdin.readline())
assert opening["method"] == "session/new"
current = os.path.basename(os.getcwd()) + ":" + sys.argv[1]
print(json.dumps({"jsonrpc":"2.0","id":opening["id"],"result":{
  "sessionId":"probe",
  "configOptions":[{
    "id":"model","name":"Model","type":"select","currentValue":current,
    "options":[{"value":current,"name":current}]
  }]
}}), flush=True)
sys.stdin.read()
"#;
    let process = ProbeSubprocess {
        command: "python3".into(),
        args: vec!["-c".to_owned(), script.to_owned(), "argument".to_owned()],
        cwd: cwd.path().to_owned(),
        env: Default::default(),
    };

    let options = probe_subprocess(&process, Duration::from_secs(2))
        .await
        .expect("subprocess probe should complete");
    let encoded = serde_json::to_value(options).expect("options serialize");

    assert_eq!(
        encoded[0]["currentValue"],
        format!(
            "{}:argument",
            cwd.path().file_name().unwrap().to_string_lossy()
        )
    );
}

#[cfg(unix)]
#[tokio::test]
async fn subprocess_exit_after_stdio_closes_is_a_process_failure() {
    let process = ProbeSubprocess {
        command: "/bin/sh".into(),
        args: vec![
            "-c".to_owned(),
            "exec 1>&-; sleep 0.05; exit 127".to_owned(),
        ],
        cwd: "/".into(),
        env: Default::default(),
    };

    let error = probe_subprocess(&process, Duration::from_secs(2))
        .await
        .expect_err("a failing child cannot provide models");

    assert!(matches!(error, ProbeError::Process(_)), "got {error:?}");
}
