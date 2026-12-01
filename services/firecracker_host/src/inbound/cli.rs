//! `firecracker-host client ...`: drive an agent from a shell (operators,
//! the end-to-end harness), through `firecracker_host_rpc`'s traits: over
//! gRPC (`--transport grpc`, the endpoint file's `grpc_url`) or REST.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use clap::Subcommand;
use firecracker_host_api::client::{HostClient, HostEndpoint};
use firecracker_host_api::exec::ExecRequest;
use firecracker_host_api::moves::{
    AdoptComputer, ExpectMove, MoveTicket, Replicate, ReplicationState,
};
use firecracker_host_api::{
    Action, ComputerId, ComputerResources, ComputerRole, ControlPlaneId, CreateComputer,
    EnrollmentDocument, EnrollmentGeneration, GoldenKey, GuestImage, PairingId, ReplaceSystemDisk,
    SetEnrollment, StageImage,
};
use firecracker_host_rpc::client::HostRpcClient;
use firecracker_host_rpc::rest::RestHost;
use firecracker_host_rpc::{CallError, ExecInput, ExecOutput, HostControl, HostMoves};
use futures::StreamExt;
use rootcause::Report;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The guest's `macro` user and its environment, as `hosted_runtimes`'
/// `GUEST_USER`.
const GUEST_UID: u32 = 1000;
const GUEST_HOME: &str = "/home/macro";
const GUEST_PATH: &str = "/run/wrappers/bin:/run/current-system/sw/bin";
/// Deadline of a TCP and TLS connect.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Deadline of each request (a create waits for a restore).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(600);
/// How often `replicate` asks whether its round ended (a CLI waiting on a
/// remote job; the agent has no push channel to the CLI).
const REPLICATION_POLL: Duration = Duration::from_millis(250);

/// The endpoint file: where the agent is and the PEM files to reach it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EndpointFile {
    url: String,
    /// The agent's gRPC listener, e.g. `https://10.150.0.17:8445`; needed
    /// for `--transport grpc`.
    #[serde(default)]
    grpc_url: Option<String>,
    client_certificate: PathBuf,
    client_key: PathBuf,
    server_certificate: PathBuf,
}

/// `--transport`: how the CLI reaches the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Transport {
    /// The REST API (`url`).
    Rest,
    /// gRPC (`grpc_url`).
    Grpc,
}

/// `--role`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Role {
    /// A person's computer.
    Person,
    /// An agent teammate's computer.
    Agent,
}

/// One client request.
#[derive(Debug, Subcommand)]
pub enum ClientCommand {
    /// Host capacity, memory, goldens.
    Host,
    /// Every golden.
    Goldens,
    /// Build a golden unless it exists.
    BuildGolden {
        #[arg(long)]
        image: String,
        #[arg(long)]
        vcpus: u8,
        #[arg(long)]
        memory_mib: u32,
    },
    /// Every image and where its staging stands.
    Images,
    /// Stage an image from a JSON `StageImage` request (image, files with
    /// url, sha256 and bytes); answers at once, see `images`.
    StageImage {
        #[arg(long)]
        request_file: PathBuf,
    },
    /// Every computer.
    List,
    /// One computer.
    Get { computer_id: ComputerId },
    /// Create a computer unless it exists.
    Create {
        computer_id: ComputerId,
        #[arg(long)]
        image: String,
        #[arg(long, default_value_t = 2)]
        vcpus: u8,
        #[arg(long, default_value_t = 2048)]
        memory_mib: u32,
        #[arg(long, default_value_t = 20)]
        root_disk_gib: u32,
        #[arg(long, default_value_t = 10)]
        home_disk_gib: u32,
        /// A JSON enrollment document; `{}` when absent.
        #[arg(long)]
        enrollment_file: Option<PathBuf>,
        #[arg(long, default_value_t = 1)]
        generation: u32,
        #[arg(long)]
        pairing_id: Option<PairingId>,
        #[arg(long, default_value = "cli")]
        control_plane_id: String,
        /// Leave it stopped.
        #[arg(long)]
        stopped: bool,
        /// Whom the computer is for.
        #[arg(long, value_enum, default_value_t = Role::Person)]
        role: Role,
        /// Answer once the guest agent answers, before macro-restore ends.
        #[arg(long)]
        return_when_resumed: bool,
    },
    /// Replace the enrollment.
    SetEnrollment {
        computer_id: ComputerId,
        #[arg(long)]
        enrollment_file: PathBuf,
        #[arg(long)]
        generation: u32,
        #[arg(long)]
        pairing_id: PairingId,
    },
    /// Remove the enrollment.
    ClearEnrollment { computer_id: ComputerId },
    /// Start (cold boot, wake or resume).
    Start { computer_id: ComputerId },
    /// Clean shutdown.
    Stop { computer_id: ComputerId },
    /// Stop, then start.
    Restart { computer_id: ComputerId },
    /// Pause in RAM.
    Freeze { computer_id: ComputerId },
    /// Resume from a freeze.
    Unfreeze { computer_id: ComputerId },
    /// Snapshot to disk and end the process.
    Hibernate { computer_id: ComputerId },
    /// Boot from a system disk of `image` (or back to the previous one),
    /// keeping `/home` and identity.
    ReplaceSystemDisk {
        computer_id: ComputerId,
        #[arg(long)]
        image: String,
    },
    /// Destroy the computer and its disks.
    Destroy { computer_id: ComputerId },
    /// On the target: accept the computer from a source holding `ticket`
    /// (e.g. `openssl rand -hex 32`).
    ExpectMove {
        computer_id: ComputerId,
        #[arg(long)]
        ticket: String,
        #[arg(long, default_value_t = 24 * 60)]
        expires_in_minutes: i64,
    },
    /// On the source: one replication round to the target's move
    /// listener (`address:port` on the host mesh); waits for it to end.
    Replicate {
        computer_id: ComputerId,
        #[arg(long)]
        target: String,
        #[arg(long)]
        ticket: String,
    },
    /// On the source: the last replication round.
    Replication { computer_id: ComputerId },
    /// On the source: shut the guest down and stage it (the next round is
    /// the final one).
    Release { computer_id: ComputerId },
    /// On the target: serve the staged computer (stopped).
    Adopt {
        computer_id: ComputerId,
        #[arg(long)]
        control_plane_id: String,
        #[arg(long)]
        generation: u32,
    },
    /// What this host holds of a moving computer.
    MoveHolding { computer_id: ComputerId },
    /// Drop the staged copy (never the live computer).
    DropStaged { computer_id: ComputerId },
    /// Run a program in the guest; stdin, stdout and stderr pass through and
    /// the exit code is ours.
    Exec {
        computer_id: ComputerId,
        /// As root instead of the guest's `macro` user.
        #[arg(long)]
        root: bool,
        #[arg(trailing_var_arg = true, required = true)]
        argv: Vec<String>,
    },
}

/// Why a client command failed: the agent's answer, shown by its Display
/// (`goldenNotReady: ...`) so scripts can match the wire code, or anything
/// local.
#[derive(Debug, thiserror::Error)]
enum CommandError {
    #[error("{0}")]
    Host(String),
    #[error("{0}")]
    Local(Report),
}

/// The agent's answer, as its Display shows it.
fn host_error(error: impl CallError) -> CommandError {
    CommandError::Host(error.to_string())
}

impl From<Report> for CommandError {
    fn from(report: Report) -> Self {
        Self::Local(report)
    }
}

impl From<std::io::Error> for CommandError {
    fn from(error: std::io::Error) -> Self {
        Self::Local(Report::new(error).into_dynamic())
    }
}

impl From<toml::de::Error> for CommandError {
    fn from(error: toml::de::Error) -> Self {
        Self::Local(Report::new(error).into_dynamic())
    }
}

impl From<serde_json::Error> for CommandError {
    fn from(error: serde_json::Error) -> Self {
        Self::Local(Report::new(error).into_dynamic())
    }
}

/// Run `command` against the agent in `endpoint` over `transport`;
/// returns the exit code.
pub async fn run(
    endpoint: PathBuf,
    transport: Transport,
    command: ClientCommand,
) -> Result<i32, Report> {
    let result = match connect(&endpoint, transport) {
        Ok(Connected::Rest(host)) => run_command(&host, command).await,
        Ok(Connected::Grpc(host)) => run_command(host.as_ref(), command).await,
        Err(error) => Err(error),
    };
    match result {
        Ok(code) => Ok(code),
        Err(CommandError::Host(error)) => Err(rootcause::report!("{error}")),
        Err(CommandError::Local(report)) => Err(report),
    }
}

enum Connected {
    Rest(RestHost),
    Grpc(Box<HostRpcClient>),
}

fn connect(endpoint: &std::path::Path, transport: Transport) -> Result<Connected, CommandError> {
    let text = std::fs::read_to_string(endpoint)?;
    let file: EndpointFile = toml::from_str(&text)?;
    let client_certificate_pem = std::fs::read_to_string(&file.client_certificate)?;
    let client_key_pem = std::fs::read_to_string(&file.client_key)?.into();
    let server_certificate_pem = std::fs::read_to_string(&file.server_certificate)?;
    Ok(match transport {
        Transport::Rest => Connected::Rest(RestHost(
            HostClient::new(&HostEndpoint {
                url: file.url,
                client_certificate_pem,
                client_key_pem,
                server_certificate_pem,
                connect_timeout: CONNECT_TIMEOUT,
                request_timeout: REQUEST_TIMEOUT,
            })
            .map_err(|error| rootcause::report!("{error}"))?,
        )),
        Transport::Grpc => {
            let url = file.grpc_url.ok_or_else(|| {
                rootcause::report!("--transport grpc needs grpc_url in the endpoint file")
            })?;
            let endpoint = macro_rpc::client::Endpoint {
                url,
                client_certificate_pem,
                client_key_pem,
                server_certificate_pem,
                connect_timeout: CONNECT_TIMEOUT,
            };
            Connected::Grpc(Box::new(
                HostRpcClient::new(&endpoint, REQUEST_TIMEOUT)
                    .map_err(|error| rootcause::report!("{error}"))?,
            ))
        }
    })
}

async fn run_command<Host>(client: &Host, command: ClientCommand) -> Result<i32, CommandError>
where
    Host: HostControl + HostMoves,
{
    let printed = match command {
        ClientCommand::Host => json(&client.host().await.map_err(host_error)?)?,
        ClientCommand::Goldens => json(&client.goldens().await.map_err(host_error)?)?,
        ClientCommand::BuildGolden {
            image,
            vcpus,
            memory_mib,
        } => json(
            &client
                .build_golden(GoldenKey {
                    image: image_name(&image)?,
                    vcpus,
                    memory_mib,
                })
                .await
                .map_err(host_error)?,
        )?,
        ClientCommand::List => json(&client.computers().await.map_err(host_error)?)?,
        ClientCommand::Get { computer_id } => {
            json(&client.computer(computer_id).await.map_err(host_error)?)?
        }
        ClientCommand::Create {
            computer_id,
            image,
            vcpus,
            memory_mib,
            root_disk_gib,
            home_disk_gib,
            enrollment_file,
            generation,
            pairing_id,
            control_plane_id,
            stopped,
            role,
            return_when_resumed,
        } => {
            let enrollment = match enrollment_file {
                Some(path) => serde_json::from_slice(&std::fs::read(path)?)?,
                None => serde_json::json!({}),
            };
            let request = CreateComputer {
                control_plane_id: ControlPlaneId::try_new(&control_plane_id)
                    .map_err(|error| rootcause::report!("{error}"))?,
                generation: EnrollmentGeneration::new(generation),
                pairing_id: pairing_id
                    .unwrap_or_else(|| PairingId::new_from_uuid(uuid::Uuid::now_v7())),
                image: image_name(&image)?,
                role: match role {
                    Role::Person => ComputerRole::Person,
                    Role::Agent => ComputerRole::Agent,
                },
                resources: ComputerResources {
                    vcpus,
                    memory_mib,
                    root_disk_gib,
                    home_disk_gib,
                },
                enrollment: EnrollmentDocument(enrollment),
                start: !stopped,
                return_when_resumed,
            };
            json(
                &client
                    .create(computer_id, request)
                    .await
                    .map_err(host_error)?,
            )?
        }
        ClientCommand::SetEnrollment {
            computer_id,
            enrollment_file,
            generation,
            pairing_id,
        } => {
            let request = SetEnrollment {
                generation: EnrollmentGeneration::new(generation),
                pairing_id,
                enrollment: EnrollmentDocument(serde_json::from_slice(&std::fs::read(
                    enrollment_file,
                )?)?),
            };
            json(
                &client
                    .set_enrollment(computer_id, request)
                    .await
                    .map_err(host_error)?,
            )?
        }
        ClientCommand::ClearEnrollment { computer_id } => {
            client
                .clear_enrollment(computer_id)
                .await
                .map_err(host_error)?;
            String::new()
        }
        ClientCommand::Start { computer_id } => power(client, computer_id, Action::Start).await?,
        ClientCommand::Stop { computer_id } => power(client, computer_id, Action::Stop).await?,
        ClientCommand::Restart { computer_id } => {
            power(client, computer_id, Action::Restart).await?
        }
        ClientCommand::Freeze { computer_id } => power(client, computer_id, Action::Freeze).await?,
        ClientCommand::Unfreeze { computer_id } => {
            power(client, computer_id, Action::Unfreeze).await?
        }
        ClientCommand::Hibernate { computer_id } => {
            power(client, computer_id, Action::Hibernate).await?
        }
        ClientCommand::Images => json(&client.images().await.map_err(host_error)?)?,
        ClientCommand::StageImage { request_file } => {
            let request: StageImage = serde_json::from_slice(&std::fs::read(request_file)?)?;
            json(&client.stage_image(request).await.map_err(host_error)?)?
        }
        ClientCommand::ReplaceSystemDisk { computer_id, image } => json(
            &client
                .replace_system_disk(
                    computer_id,
                    ReplaceSystemDisk {
                        image: image_name(&image)?,
                    },
                )
                .await
                .map_err(host_error)?,
        )?,
        ClientCommand::Destroy { computer_id } => {
            client.destroy(computer_id).await.map_err(host_error)?;
            String::new()
        }
        ClientCommand::ExpectMove {
            computer_id,
            ticket,
            expires_in_minutes,
        } => json(
            &client
                .expect_move(
                    computer_id,
                    ExpectMove {
                        ticket: MoveTicket::new(ticket),
                        expires_at: chrono::Utc::now()
                            + chrono::Duration::minutes(expires_in_minutes),
                    },
                )
                .await
                .map_err(host_error)?,
        )?,
        ClientCommand::Replicate {
            computer_id,
            target,
            ticket,
        } => {
            let mut replication = client
                .replicate(
                    computer_id,
                    Replicate {
                        target,
                        ticket: MoveTicket::new(ticket),
                    },
                )
                .await
                .map_err(host_error)?;
            while replication.state == ReplicationState::Running {
                tokio::time::sleep(REPLICATION_POLL).await;
                replication = client.replication(computer_id).await.map_err(host_error)?;
            }
            let failed = matches!(replication.state, ReplicationState::Failed { .. });
            println!("{}", json(&replication)?);
            return Ok(i32::from(failed));
        }
        ClientCommand::Replication { computer_id } => {
            json(&client.replication(computer_id).await.map_err(host_error)?)?
        }
        ClientCommand::Release { computer_id } => {
            json(&client.release(computer_id).await.map_err(host_error)?)?
        }
        ClientCommand::Adopt {
            computer_id,
            control_plane_id,
            generation,
        } => json(
            &client
                .adopt(
                    computer_id,
                    AdoptComputer {
                        control_plane_id: ControlPlaneId::try_new(&control_plane_id)
                            .map_err(|error| rootcause::report!("{error}"))?,
                        generation: EnrollmentGeneration::new(generation),
                    },
                )
                .await
                .map_err(host_error)?,
        )?,
        ClientCommand::MoveHolding { computer_id } => {
            json(&client.move_holding(computer_id).await.map_err(host_error)?)?
        }
        ClientCommand::DropStaged { computer_id } => {
            client.drop_staged(computer_id).await.map_err(host_error)?;
            String::new()
        }
        ClientCommand::Exec {
            computer_id,
            root,
            argv,
        } => return exec(client, computer_id, root, argv).await,
    };
    if !printed.is_empty() {
        println!("{printed}");
    }
    Ok(0)
}

fn image_name(image: &str) -> Result<GuestImage, CommandError> {
    GuestImage::try_new(image).map_err(|error| rootcause::report!("{error}").into())
}

fn json(value: &impl serde::Serialize) -> Result<String, CommandError> {
    Ok(serde_json::to_string_pretty(value)?)
}

async fn power(
    client: &impl HostControl,
    computer_id: ComputerId,
    action: Action,
) -> Result<String, CommandError> {
    json(
        &client
            .power(computer_id, action)
            .await
            .map_err(host_error)?,
    )
}

async fn exec(
    client: &impl HostControl,
    computer_id: ComputerId,
    root: bool,
    argv: Vec<String>,
) -> Result<i32, CommandError> {
    let (uid, home) = if root {
        (0, "/root")
    } else {
        (GUEST_UID, GUEST_HOME)
    };
    let request = ExecRequest {
        argv,
        uid,
        gid: uid,
        env: BTreeMap::from([
            ("HOME".to_owned(), home.to_owned()),
            ("PATH".to_owned(), GUEST_PATH.to_owned()),
        ]),
        cwd: home.to_owned(),
        trace_id: None,
    };
    let (input, receiver) = tokio::sync::mpsc::channel::<ExecInput>(16);
    let input_stream = futures::stream::unfold(receiver, |mut receiver| async move {
        let input = receiver.recv().await?;
        Some((input, receiver))
    })
    .boxed();
    let mut output = client
        .exec(computer_id, request, input_stream, None)
        .await
        .map_err(host_error)?;

    let feed = async move {
        let mut stdin = tokio::io::stdin();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            match stdin.read(&mut buffer).await {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    if input
                        .send(ExecInput::Stdin(buffer[..read].to_vec()))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }
        let _ = input.send(ExecInput::CloseStdin).await;
        // Keep the input open: over REST, closing it would kill the program.
        std::future::pending::<()>().await;
    };
    let relay = async {
        let mut stdout = tokio::io::stdout();
        let mut stderr = tokio::io::stderr();
        loop {
            match output.next().await.transpose().map_err(host_error)? {
                Some(ExecOutput::Stdout(bytes)) => {
                    stdout.write_all(&bytes).await?;
                    stdout.flush().await?;
                }
                Some(ExecOutput::Stderr(bytes)) => {
                    stderr.write_all(&bytes).await?;
                    stderr.flush().await?;
                }
                Some(ExecOutput::Exited(code)) => return Ok::<_, CommandError>(code),
                Some(ExecOutput::Failed(message)) => {
                    return Err(rootcause::report!("exec failed: {message}").into());
                }
                None => return Err(rootcause::report!("the agent closed the exec").into()),
            }
        }
    };
    tokio::select! {
        () = feed => Err(rootcause::report!("stdin relay ended").into()),
        code = relay => code,
    }
}
