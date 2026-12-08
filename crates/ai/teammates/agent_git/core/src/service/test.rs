use macro_user_id::cowlike::CowLike;

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use chrono::Utc;
use futures::StreamExt;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;
use crate::models::{AgentRepo, GitProcessLimits, RepoTokenHash, StoredCloneToken};
use crate::template::{PersonaSeed, RenderedFile, WORKSPACE_TEMPLATE};

/// The agent teammates rollout, on or off for [`ADMIN`], who invited
/// [`AGENT`]. Like PostHog's targeting, it never matches the agent itself.
struct Rollout(bool);

impl feature_flags_core::FeatureFlags for Rollout {
    async fn load(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> Result<feature_flags_core::FlagSnapshot, rootcause::Report> {
        Ok(feature_flags_core::FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.to_owned(),
            feature_flags_core::FlagValue::Boolean(self.0 && user.as_ref() == ADMIN),
        )]))
    }
}

/// [`AGENT`] was invited by [`ADMIN`].
fn invited_by_admin() -> agent_credentials::FakeAgentCreators {
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::try_from(AGENT.to_owned()).unwrap(),
        MacroUserIdStr::try_from(ADMIN.to_owned()).unwrap(),
    );
    creators
}

#[derive(Clone, Default)]
struct FakeRepos {
    rows: Arc<Mutex<HashMap<String, AgentRepo>>>,
    pushes: Arc<Mutex<Vec<(String, u64)>>>,
    /// One lock per repo, waited on like the advisory lock.
    locks: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
    /// Repos whose lock a guard holds now.
    locked: Arc<Mutex<Vec<String>>>,
    /// Every lock taken, in order.
    lock_log: Arc<Mutex<Vec<String>>>,
    /// Writing a row fails, as with the database down.
    fail_upsert: bool,
    /// The job index, by agent and job id.
    jobs: Arc<Mutex<HashMap<(String, String), crate::jobs::IndexedJob>>>,
    /// Job index writes: how many rows each wrote.
    job_writes: Arc<Mutex<Vec<usize>>>,
    /// Clone tokens by digest, with who minted each.
    clone_tokens: Arc<Mutex<HashMap<String, (StoredCloneToken, String)>>>,
}

/// Holds its repo's lock and its entry in [`FakeRepos::locked`] until dropped.
struct FakeLock {
    agent_user_id: String,
    locked: Arc<Mutex<Vec<String>>>,
    _guard: tokio::sync::OwnedMutexGuard<()>,
}

impl Drop for FakeLock {
    fn drop(&mut self) {
        self.locked
            .lock()
            .unwrap()
            .retain(|held| held != &self.agent_user_id);
    }
}

impl RepoRepository for FakeRepos {
    type Err = std::io::Error;
    type Lock = FakeLock;

    async fn lock_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<FakeLock, std::io::Error> {
        let agent_user_id = agent_user_id.as_ref().to_owned();
        let lock = self
            .locks
            .lock()
            .unwrap()
            .entry(agent_user_id.clone())
            .or_default()
            .clone();
        let guard = lock.lock_owned().await;
        self.locked.lock().unwrap().push(agent_user_id.clone());
        self.lock_log.lock().unwrap().push(agent_user_id.clone());
        Ok(FakeLock {
            agent_user_id,
            locked: self.locked.clone(),
            _guard: guard,
        })
    }

    async fn try_lock_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<FakeLock>, std::io::Error> {
        let agent_user_id = agent_user_id.as_ref().to_owned();
        let lock = self
            .locks
            .lock()
            .unwrap()
            .entry(agent_user_id.clone())
            .or_default()
            .clone();
        let Ok(guard) = lock.try_lock_owned() else {
            return Ok(None);
        };
        self.locked.lock().unwrap().push(agent_user_id.clone());
        self.lock_log.lock().unwrap().push(agent_user_id.clone());
        Ok(Some(FakeLock {
            agent_user_id,
            locked: self.locked.clone(),
            _guard: guard,
        }))
    }

    async fn find_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<AgentRepo>, std::io::Error> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .get(agent_user_id.as_ref())
            .cloned())
    }

    async fn upsert_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        token_hash: &RepoTokenHash,
    ) -> Result<bool, std::io::Error> {
        if self.fail_upsert {
            return Err(std::io::Error::other("database unavailable"));
        }
        let mut rows = self.rows.lock().unwrap();

        if let Some(row) = rows.get_mut(agent_user_id.as_ref()) {
            if row.team_id != team_id {
                return Ok(false);
            }
            row.token_hash = token_hash.clone();
            return Ok(true);
        }

        rows.insert(
            agent_user_id.as_ref().to_owned(),
            AgentRepo {
                agent_user_id: MacroUserIdStr::try_from(agent_user_id.as_ref().to_owned()).unwrap(),
                team_id,
                token_hash: token_hash.clone(),
                size_bytes: None,
                created_at: Utc::now(),
                last_push_at: None,
            },
        );
        Ok(true)
    }

    async fn insert_repo_if_missing(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        token_hash: &RepoTokenHash,
    ) -> Result<(), std::io::Error> {
        self.rows
            .lock()
            .unwrap()
            .entry(agent_user_id.as_ref().to_owned())
            .or_insert_with(|| AgentRepo {
                agent_user_id: MacroUserIdStr::try_from(agent_user_id.as_ref().to_owned()).unwrap(),
                team_id,
                token_hash: token_hash.clone(),
                size_bytes: None,
                created_at: Utc::now(),
                last_push_at: None,
            });
        Ok(())
    }

    async fn record_push(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        size_bytes: u64,
    ) -> Result<(), std::io::Error> {
        self.pushes
            .lock()
            .unwrap()
            .push((agent_user_id.as_ref().to_owned(), size_bytes));
        Ok(())
    }

    async fn delete_repo(&self, agent_user_id: &MacroUserIdStr<'_>) -> Result<(), std::io::Error> {
        self.rows.lock().unwrap().remove(agent_user_id.as_ref());
        Ok(())
    }

    async fn insert_clone_token(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        token_hash: &RepoTokenHash,
        minted_by: &MacroUserIdStr<'_>,
        expires_at: chrono::DateTime<Utc>,
    ) -> Result<(), std::io::Error> {
        self.clone_tokens.lock().unwrap().insert(
            token_hash.as_str().to_owned(),
            (
                StoredCloneToken {
                    agent_user_id: MacroUserIdStr::try_from(agent_user_id.as_ref().to_owned())
                        .unwrap(),
                    minted_by: MacroUserIdStr::try_from(minted_by.as_ref().to_owned()).unwrap(),
                    expires_at,
                    spent_at: None,
                },
                minted_by.as_ref().to_owned(),
            ),
        );
        Ok(())
    }

    async fn find_clone_token(
        &self,
        token_hash: &RepoTokenHash,
    ) -> Result<Option<StoredCloneToken>, std::io::Error> {
        Ok(self
            .clone_tokens
            .lock()
            .unwrap()
            .get(token_hash.as_str())
            .map(|(stored, _)| stored.clone()))
    }

    async fn spend_clone_token(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        token_hash: &RepoTokenHash,
    ) -> Result<bool, std::io::Error> {
        let mut tokens = self.clone_tokens.lock().unwrap();
        let Some((stored, _)) = tokens.get_mut(token_hash.as_str()) else {
            return Ok(false);
        };
        if !stored.usable_for(agent_user_id, Utc::now()) {
            return Ok(false);
        }
        stored.spent_at = Some(Utc::now());
        Ok(true)
    }

    async fn indexed_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<(String, String)>, std::io::Error> {
        Ok(self
            .jobs
            .lock()
            .unwrap()
            .iter()
            .filter(|((agent, _), _)| agent == agent_user_id.as_ref())
            .map(|((_, job_id), row)| (job_id.clone(), row.blob_sha.clone()))
            .collect())
    }

    async fn replace_indexed_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        jobs: &[crate::jobs::IndexedJob],
        removed: &[String],
    ) -> Result<(), std::io::Error> {
        let mut index = self.jobs.lock().unwrap();
        for job_id in removed {
            index.remove(&(agent_user_id.as_ref().to_owned(), job_id.clone()));
        }
        for job in jobs {
            index.insert(
                (agent_user_id.as_ref().to_owned(), job.job_id.clone()),
                job.clone(),
            );
        }
        self.job_writes.lock().unwrap().push(jobs.len());
        Ok(())
    }
}

/// `main`'s files by agent and path, with the message that committed them.
type MainFiles = HashMap<(String, String), (Vec<u8>, String)>;

#[derive(Clone, Default)]
struct FakeStore {
    repos: Arc<Mutex<HashSet<String>>>,
    size_bytes: u64,
    /// `main`'s files by agent and path, with the message that committed them.
    files: Arc<Mutex<MainFiles>>,
    /// Files written into the initial commit when a repo is first created.
    created_files: Arc<Mutex<HashMap<String, Vec<RenderedFile>>>>,
}

impl RepoStore for FakeStore {
    type Err = Infallible;
    async fn create_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        files: &[RenderedFile],
    ) -> Result<bool, Infallible> {
        let created = self
            .repos
            .lock()
            .unwrap()
            .insert(agent_user_id.as_ref().to_owned());
        if created {
            self.created_files
                .lock()
                .unwrap()
                .insert(agent_user_id.as_ref().to_owned(), files.to_vec());
        }
        Ok(created)
    }

    async fn delete_repo(&self, agent_user_id: &MacroUserIdStr<'_>) -> Result<(), Infallible> {
        self.repos.lock().unwrap().remove(agent_user_id.as_ref());
        Ok(())
    }

    async fn repo_size_bytes(
        &self,
        _agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<u64, Infallible> {
        Ok(self.size_bytes)
    }

    async fn job_files(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<crate::jobs::JobListing>, Infallible> {
        if !self.repos.lock().unwrap().contains(agent_user_id.as_ref()) {
            return Ok(None);
        }
        let prefix = format!("{}/", crate::jobs::JOBS_DIRECTORY);
        let mut files: Vec<_> = self
            .files
            .lock()
            .unwrap()
            .iter()
            .filter(|((agent, _), _)| agent == agent_user_id.as_ref())
            .filter_map(|((_, path), (contents, _))| {
                let job_id = path
                    .strip_prefix(&prefix)?
                    .strip_suffix(crate::jobs::JOB_FILE_SUFFIX)?;
                Some(crate::jobs::JobFile {
                    job_id: job_id.to_owned(),
                    blob_sha: fake_blob_sha(contents),
                })
            })
            .collect();
        files.sort_by(|a, b| a.job_id.cmp(&b.job_id));
        Ok(Some(crate::jobs::JobListing {
            commit_sha: "fake-main".to_owned(),
            files,
        }))
    }

    async fn read_blob(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        blob_sha: &str,
    ) -> Result<Vec<u8>, Infallible> {
        Ok(self
            .files
            .lock()
            .unwrap()
            .iter()
            .find(|((agent, _), (contents, _))| {
                agent == agent_user_id.as_ref() && fake_blob_sha(contents) == blob_sha
            })
            .map(|(_, (contents, _))| contents.clone())
            .unwrap_or_default())
    }

    async fn read_file(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        path: &str,
    ) -> Result<Option<Vec<u8>>, Infallible> {
        Ok(self
            .files
            .lock()
            .unwrap()
            .get(&(agent_user_id.as_ref().to_owned(), path.to_owned()))
            .map(|(contents, _)| contents.clone()))
    }

    async fn commit_file(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        path: &str,
        contents: &[u8],
        message: &str,
    ) -> Result<(), Infallible> {
        self.files.lock().unwrap().insert(
            (agent_user_id.as_ref().to_owned(), path.to_owned()),
            (contents.to_vec(), message.to_owned()),
        );
        Ok(())
    }
}

#[derive(Clone, Default)]
struct FakeAdmins {
    admins: HashSet<(Uuid, String)>,
}

impl TeamAdmins for FakeAdmins {
    type Err = Infallible;

    async fn is_team_admin(
        &self,
        team_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<bool, Infallible> {
        Ok(self
            .admins
            .contains(&(team_id, user_id.as_ref().to_owned())))
    }
}

#[derive(Clone)]
struct FakeLimiter {
    remaining: Arc<Mutex<u32>>,
}

impl PushRateLimiter for FakeLimiter {
    type Err = Infallible;

    async fn try_acquire_push(
        &self,
        _agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<bool, Infallible> {
        let mut remaining = self.remaining.lock().unwrap();
        if *remaining == 0 {
            return Ok(false);
        }
        *remaining -= 1;
        Ok(true)
    }
}

/// Answers 200 with the bytes it read, so tests can see the body limit. Its
/// "process" lives until the response body is dropped, keeping the hold.
#[derive(Clone, Default)]
struct EchoBackend {
    served: Arc<Mutex<Vec<(String, GitAccess)>>>,
    input_limits: Arc<Mutex<Vec<Option<u64>>>>,
    /// The `Git-Protocol` each request reached git with.
    protocols: Arc<Mutex<Vec<Option<String>>>>,
}

impl GitBackend for EchoBackend {
    type Err = std::io::Error;

    async fn serve(
        &self,
        repo: &AuthorizedRepo,
        request: GitRequest,
        hold: GitHold,
    ) -> Result<GitResponse, std::io::Error> {
        self.input_limits
            .lock()
            .unwrap()
            .push(repo.max_input_size());
        self.protocols
            .lock()
            .unwrap()
            .push(request.git_protocol.clone());
        self.served
            .lock()
            .unwrap()
            .push((repo.agent_user_id().as_ref().to_owned(), repo.access()));

        let mut received = Vec::new();
        let mut body = request.body;
        while let Some(chunk) = body.next().await {
            received.extend_from_slice(&chunk?);
        }

        Ok(GitResponse {
            status: 200,
            headers: Vec::new(),
            body: Box::pin(
                futures::stream::iter([Ok(Bytes::from(received))]).map(move |chunk| {
                    let _hold = &hold;
                    chunk
                }),
            ),
            pushed: None,
        })
    }
}

fn request(endpoint: GitEndpoint, body: &'static [u8]) -> GitRequest {
    GitRequest {
        endpoint,
        content_type: None,
        content_encoding: None,
        git_protocol: None,
        body: Box::pin(futures::stream::iter([Ok(Bytes::from_static(body))])),
    }
}

const AGENT: &str = "macro|agent@example.com";
const ADMIN: &str = "macro|admin@example.com";
const MEMBER: &str = "macro|member@example.com";
const TEAM: Uuid = Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0001);

#[tokio::test]
async fn the_agent_token_pushes_and_an_admin_session_only_reads() {
    let repos = FakeRepos::default();
    let backend = EchoBackend::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: repos.clone(),
            store: FakeStore {
                repos: Arc::default(),
                size_bytes: 1_000,
                files: Arc::default(),
                created_files: Arc::default(),
            },
            admins: FakeAdmins {
                admins: HashSet::from([(TEAM, ADMIN.to_owned())]),
            },
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: backend.clone(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();

    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    assert!(created.token.expose().starts_with("mrt_"));

    service
        .serve_git(
            GitCredential::RepoToken(
                RepoToken::parse(created.token.expose().to_owned()).expect("minted token"),
            ),
            &agent,
            request(GitEndpoint::Rpc(GitService::ReceivePack), b"pack"),
        )
        .await
        .unwrap();
    assert_eq!(
        *backend.input_limits.lock().unwrap(),
        vec![Some(500_000_000 - 1_000)]
    );
    assert_eq!(
        *repos.pushes.lock().unwrap(),
        vec![(AGENT.to_owned(), 1_000)]
    );

    service
        .serve_git(
            GitCredential::User(MacroUserIdStr::try_from(ADMIN.to_owned()).unwrap()),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await
        .unwrap();

    let admin_push = service
        .serve_git(
            GitCredential::User(MacroUserIdStr::try_from(ADMIN.to_owned()).unwrap()),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::ReceivePack), b""),
        )
        .await;
    assert!(matches!(
        admin_push,
        Err(AgentGitError::Forbidden(GitAccess::Push))
    ));

    let member_read = service
        .serve_git(
            GitCredential::User(MacroUserIdStr::try_from(MEMBER.to_owned()).unwrap()),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await;
    // To anyone but an admin, an existing repo answers as a missing one.
    assert!(matches!(member_read, Err(AgentGitError::InvalidToken)));
    let member_push = service
        .serve_git(
            GitCredential::User(MacroUserIdStr::try_from(MEMBER.to_owned()).unwrap()),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::ReceivePack), b""),
        )
        .await;
    assert!(matches!(member_push, Err(AgentGitError::InvalidToken)));

    assert_eq!(
        *backend.served.lock().unwrap(),
        vec![
            (AGENT.to_owned(), GitAccess::Push),
            (AGENT.to_owned(), GitAccess::Read),
        ]
    );
}

#[tokio::test]
async fn creating_again_replaces_the_token_and_another_team_is_refused() {
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();

    let first = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    let second = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();

    let with_first = service
        .serve_git(
            GitCredential::RepoToken(first.token),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await;
    assert!(matches!(with_first, Err(AgentGitError::InvalidToken)));

    service
        .serve_git(
            GitCredential::RepoToken(second.token),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await
        .unwrap();

    let other_team = service
        .create_repo(
            agent,
            Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0002),
            &seed(),
        )
        .await;
    assert!(matches!(other_team, Err(AgentGitError::TeamMismatch)));
}

#[tokio::test]
async fn pushes_stop_at_the_size_cap_and_the_rate_limit() {
    let full_store = FakeStore {
        repos: Arc::default(),
        size_bytes: 500,
        files: Arc::default(),
        created_files: Arc::default(),
    };
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: full_store,
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(1)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 504,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();

    // 4 bytes of room: a 5-byte pack fails while streaming.
    let response = service
        .serve_git(
            GitCredential::RepoToken(created.token.clone()),
            &agent,
            request(GitEndpoint::Rpc(GitService::ReceivePack), b"12345"),
        )
        .await;
    assert!(matches!(response, Err(AgentGitError::Internal(_))));

    let rate_limited = service
        .serve_git(
            GitCredential::RepoToken(created.token.clone()),
            &agent,
            request(GitEndpoint::Rpc(GitService::ReceivePack), b"1"),
        )
        .await;
    assert!(matches!(rate_limited, Err(AgentGitError::PushRateLimited)));

    // Fetches are never limited.
    service
        .serve_git(
            GitCredential::RepoToken(created.token),
            &agent,
            request(GitEndpoint::Rpc(GitService::UploadPack), b"want"),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_full_repo_refuses_the_push_advertisement() {
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore {
                repos: Arc::default(),
                size_bytes: 600,
                files: Arc::default(),
                created_files: Arc::default(),
            },
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();

    let response = service
        .serve_git(
            GitCredential::RepoToken(created.token),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::ReceivePack), b""),
        )
        .await;
    assert!(matches!(
        response,
        Err(AgentGitError::RepoTooLarge {
            size_bytes: 600,
            limit_bytes: 500
        })
    ));
}

#[tokio::test]
async fn deleting_removes_the_repo_and_the_row() {
    let repos = FakeRepos::default();
    let store = FakeStore::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: repos.clone(),
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();

    service.delete_repo(&agent).await.unwrap();
    service.delete_repo(&agent).await.unwrap();

    assert!(repos.rows.lock().unwrap().is_empty());
    assert!(store.repos.lock().unwrap().is_empty());
    let missing = service
        .serve_git(
            GitCredential::User(MacroUserIdStr::try_from(ADMIN.to_owned()).unwrap()),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await;
    assert!(matches!(missing, Err(AgentGitError::InvalidToken)));
}

#[tokio::test]
async fn voices_are_read_and_committed_only_for_the_repos_team() {
    let store = FakeStore::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let other_team = Uuid::from_u128(2);
    let voice = VoiceConfig {
        model: crate::voice::VoiceModel::parse("aura-2-thalia-en").unwrap(),
    };

    assert!(matches!(
        service.set_voice(&agent, TEAM, &voice).await,
        Err(AgentGitError::NotFound)
    ));
    service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    assert!(matches!(
        service.voice(&agent, TEAM).await,
        Err(AgentGitError::NoVoice)
    ));
    assert!(matches!(
        service.set_voice(&agent, other_team, &voice).await,
        Err(AgentGitError::TeamMismatch)
    ));
    assert!(matches!(
        service.voice(&agent, other_team).await,
        Err(AgentGitError::TeamMismatch)
    ));

    service.set_voice(&agent, TEAM, &voice).await.unwrap();
    assert_eq!(service.voice(&agent, TEAM).await.unwrap(), voice);
    assert_eq!(
        store.files.lock().unwrap()[&(AGENT.to_owned(), "config/voice.json".to_owned())],
        (
            b"{\n  \"model\": \"aura-2-thalia-en\"\n}\n".to_vec(),
            "Set call voice".to_owned()
        )
    );

    // The agent may commit anything to its own repo.
    store.files.lock().unwrap().insert(
        (AGENT.to_owned(), "config/voice.json".to_owned()),
        (br#"{"model":"not-a-voice"}"#.to_vec(), "agent".to_owned()),
    );
    assert!(matches!(
        service.voice(&agent, TEAM).await,
        Err(AgentGitError::NoVoice)
    ));
}

#[tokio::test]
async fn an_admins_rename_and_job_change_keep_what_else_the_files_hold() {
    let store = FakeStore::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let rename = ProfileChange {
        name: Some("Ada Lovelace".to_owned()),
        job_description: None,
    };

    assert!(matches!(
        service.set_profile(&agent, TEAM, &rename).await,
        Err(AgentGitError::NotFound)
    ));
    service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    assert!(matches!(
        service
            .set_profile(&agent, Uuid::from_u128(2), &rename)
            .await,
        Err(AgentGitError::TeamMismatch)
    ));

    // What the agent itself wrote stays: its job pool, and the style it
    // gave itself.
    let file = |path: &str| (AGENT.to_owned(), path.to_owned());
    store.files.lock().unwrap().insert(
        file("agent.json"),
        (
            br#"{"name":"Ada","jobPool":2}"#.to_vec(),
            "agent".to_owned(),
        ),
    );
    store.files.lock().unwrap().insert(
        file("config/persona.json"),
        (
            br#"{"jobDescription":"Bookkeeping","personality":"Dry","style":"Brief"}"#.to_vec(),
            "agent".to_owned(),
        ),
    );
    service
        .set_profile(
            &agent,
            TEAM,
            &ProfileChange {
                name: Some("Ada Lovelace".to_owned()),
                job_description: Some("Runs payroll".to_owned()),
            },
        )
        .await
        .unwrap();

    let files = store.files.lock().unwrap().clone();
    let (settings, settings_message) = &files[&file("agent.json")];
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(settings).unwrap(),
        serde_json::json!({"name": "Ada Lovelace", "jobPool": 2})
    );
    assert_eq!(settings_message, "Rename the agent");
    let (persona, persona_message) = &files[&file("config/persona.json")];
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(persona).unwrap(),
        serde_json::json!({"jobDescription": "Runs payroll", "personality": "Dry", "style": "Brief"})
    );
    assert_eq!(persona_message, "Change the agent's job description");
}

#[tokio::test]
async fn a_job_for_an_agent_invited_by_name_only_writes_a_readable_persona() {
    let store = FakeStore::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();

    service
        .set_profile(
            &agent,
            TEAM,
            &ProfileChange {
                name: None,
                job_description: Some("Runs payroll".to_owned()),
            },
        )
        .await
        .unwrap();

    let files = store.files.lock().unwrap().clone();
    let (persona, _) = &files[&(AGENT.to_owned(), "config/persona.json".to_owned())];
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(persona).unwrap(),
        serde_json::json!({"jobDescription": "Runs payroll", "personality": ""})
    );
}

#[test]
fn an_invite_voice_replaces_the_template_default() {
    let mut chosen = seed();
    chosen.voice = Some(crate::voice::VoiceModel::parse("aura-2-thalia-en").unwrap());
    let files = WORKSPACE_TEMPLATE.render(&agent(), &chosen).unwrap();
    let voices: Vec<_> = files
        .iter()
        .filter(|file| file.path == "config/voice.json")
        .collect();

    assert_eq!(voices.len(), 1);
    assert_eq!(
        voices[0].contents,
        "{\n  \"model\": \"aura-2-thalia-en\"\n}\n"
    );
}

fn seed() -> PersonaSeed {
    PersonaSeed {
        name: "Sam".to_owned(),
        job_description: "Books venues.".to_owned(),
        personality: "Warm and direct.".to_owned(),
        voice: None,
        creator_id: Some(
            MacroUserIdStr::parse_from_str("macro|admin@example.com")
                .expect("creator id")
                .into_owned(),
        ),
    }
}

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|sam@agents.example.com")
        .expect("agent id")
        .into_owned()
}

#[test]
fn the_settings_name_the_agent_and_its_owner() {
    let files = WORKSPACE_TEMPLATE.render(&agent(), &seed()).unwrap();
    let settings = files
        .iter()
        .find(|file| file.path == "agent.json")
        .expect("agent.json is rendered");
    let settings: serde_json::Value = serde_json::from_str(&settings.contents).unwrap();

    assert_eq!(settings["owner"], "macro|admin@example.com");
    assert_eq!(settings["me"], "macro|sam@agents.example.com");
    assert_eq!(settings["name"], "Sam");
    assert_eq!(settings["email"], "sam@agents.example.com");
    // The owner's time zone is Macro's, never the repository's.
    assert!(settings.get("timeZone").is_none());
    assert!(settings.get("model").is_none());
    assert!(settings.get("thinking").is_none());
    assert!(!files.iter().any(|file| file.path == "agent.example.json"));
}

#[test]
fn the_invite_description_is_seeded_as_data() {
    let files = WORKSPACE_TEMPLATE.render(&agent(), &seed()).unwrap();
    let persona = files
        .iter()
        .find(|file| file.path == "config/persona.json")
        .expect("the description is seeded");

    assert_eq!(
        persona.contents,
        "{\n  \"jobDescription\": \"Books venues.\",\n  \"personality\": \"Warm and direct.\"\n}\n"
    );
    assert!(
        !files
            .iter()
            .any(|file| file.path.starts_with("state/memory/identity"))
    );
}

#[test]
fn an_invite_without_a_description_leaves_the_identity_to_the_owner() {
    let mut persona = seed();
    persona.job_description = " ".to_owned();
    persona.personality = String::new();
    let files = WORKSPACE_TEMPLATE.render(&agent(), &persona).unwrap();

    assert!(!files.iter().any(|file| file.path == "config/persona.json"));
}

#[test]
fn a_seed_without_an_owner_is_refused() {
    let mut persona = seed();
    persona.creator_id = None;

    assert!(matches!(
        WORKSPACE_TEMPLATE.render(&agent(), &persona),
        Err(crate::template::RenderError::MissingCreator)
    ));
}

#[tokio::test]
async fn creating_a_repo_without_a_creator_is_refused() {
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let mut persona = seed();
    persona.creator_id = None;

    let created = service
        .create_repo(
            MacroUserIdStr::try_from(AGENT.to_owned()).unwrap(),
            TEAM,
            &persona,
        )
        .await;

    assert!(matches!(created, Err(AgentGitError::MissingCreator)));
}

#[tokio::test]
async fn recovery_preserves_live_tokens_and_recreates_missing_resources() {
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let original = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    let recovered = service
        .ensure_repo(agent.clone(), TEAM, &seed(), original.token.clone())
        .await
        .unwrap();
    assert_eq!(recovered.token.hash(), original.token.hash());
    assert!(matches!(
        service
            .ensure_repo(agent.clone(), TEAM, &seed(), RepoToken::generate())
            .await,
        Err(AgentGitError::InvalidToken)
    ));
    assert!(matches!(
        service
            .ensure_repo(
                agent.clone(),
                Uuid::now_v7(),
                &seed(),
                original.token.clone()
            )
            .await,
        Err(AgentGitError::TeamMismatch)
    ));
    service.adapters.store.delete_repo(&agent).await.unwrap();
    service
        .ensure_repo(agent.clone(), TEAM, &seed(), original.token.clone())
        .await
        .unwrap();
    assert!(
        service
            .adapters
            .store
            .repos
            .lock()
            .unwrap()
            .contains(agent.as_ref())
    );
    service.adapters.repos.delete_repo(&agent).await.unwrap();
    service
        .ensure_repo(agent.clone(), TEAM, &seed(), original.token.clone())
        .await
        .unwrap();
    let row = service
        .adapters
        .repos
        .find_repo(&agent)
        .await
        .unwrap()
        .unwrap();
    assert!(row.token_hash.matches(&original.token.hash()));
}

/// A blob id for fake contents: any stable digest will do.
fn fake_blob_sha(contents: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(contents))
}

/// Pause recovery immediately before it publishes storage to overlap deletion.
struct PausedStore {
    store: FakeStore,
    creating: Arc<tokio::sync::Notify>,
    resume: Arc<tokio::sync::Notify>,
}

impl RepoStore for PausedStore {
    type Err = Infallible;
    async fn create_repo(
        &self,
        agent: &MacroUserIdStr<'_>,
        files: &[RenderedFile],
    ) -> Result<bool, Self::Err> {
        self.creating.notify_one();
        self.resume.notified().await;
        self.store.create_repo(agent, files).await
    }

    async fn delete_repo(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        self.store.delete_repo(agent).await
    }

    async fn repo_size_bytes(&self, agent: &MacroUserIdStr<'_>) -> Result<u64, Self::Err> {
        self.store.repo_size_bytes(agent).await
    }

    async fn read_file(
        &self,
        agent: &MacroUserIdStr<'_>,
        path: &str,
    ) -> Result<Option<Vec<u8>>, Self::Err> {
        self.store.read_file(agent, path).await
    }

    async fn job_files(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<crate::jobs::JobListing>, Self::Err> {
        self.store.job_files(agent).await
    }

    async fn read_blob(
        &self,
        agent: &MacroUserIdStr<'_>,
        blob_sha: &str,
    ) -> Result<Vec<u8>, Self::Err> {
        self.store.read_blob(agent, blob_sha).await
    }

    async fn commit_file(
        &self,
        agent: &MacroUserIdStr<'_>,
        path: &str,
        contents: &[u8],
        message: &str,
    ) -> Result<(), Self::Err> {
        self.store.commit_file(agent, path, contents, message).await
    }
}

#[tokio::test]
async fn deletion_waits_for_recovery_and_removes_its_published_storage() {
    let creating = Arc::new(tokio::sync::Notify::new());
    let resume = Arc::new(tokio::sync::Notify::new());
    let store = FakeStore::default();
    let repos = FakeRepos::default();
    let service = Arc::new(AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: repos.clone(),
            store: PausedStore {
                store: store.clone(),
                creating: creating.clone(),
                resume: resume.clone(),
            },
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    ));
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let recovery_service = service.clone();
    let recovery_agent = agent.clone();
    let recovery = tokio::spawn(async move {
        recovery_service
            .ensure_repo(recovery_agent, TEAM, &seed(), RepoToken::generate())
            .await
    });
    creating.notified().await;
    let mut deletion = Box::pin(service.delete_repo(&agent));
    // Poll deletion while recovery is paused: it must wait for publication.
    assert!(futures::poll!(deletion.as_mut()).is_pending());
    resume.notify_one();
    recovery.await.unwrap().unwrap();
    deletion.await.unwrap();
    assert!(repos.find_repo(&agent).await.unwrap().is_none());
    assert!(!store.repos.lock().unwrap().contains(agent.as_ref()));
}

#[tokio::test]
async fn a_push_holds_the_repo_lock_until_its_response_ends_and_management_takes_it() {
    let repos = FakeRepos::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: repos.clone(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    assert_eq!(*repos.lock_log.lock().unwrap(), vec![AGENT.to_owned()]);
    assert!(repos.locked.lock().unwrap().is_empty());

    let push = service
        .serve_git(
            GitCredential::RepoToken(created.token.clone()),
            &agent,
            request(GitEndpoint::Rpc(GitService::ReceivePack), b"pack"),
        )
        .await
        .unwrap();
    // git is still receiving while the response streams.
    assert_eq!(*repos.locked.lock().unwrap(), vec![AGENT.to_owned()]);
    let body: Vec<_> = push.body.collect().await;
    assert_eq!(body.len(), 1);
    assert!(repos.locked.lock().unwrap().is_empty());

    // Reads never wait for a push.
    service
        .serve_git(
            GitCredential::RepoToken(created.token.clone()),
            &agent,
            request(GitEndpoint::Rpc(GitService::UploadPack), b""),
        )
        .await
        .unwrap();
    service.delete_repo(&agent).await.unwrap();
    assert_eq!(
        *repos.lock_log.lock().unwrap(),
        vec![AGENT.to_owned(), AGENT.to_owned(), AGENT.to_owned()]
    );
    assert!(repos.locked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_second_push_while_one_holds_the_repo_is_busy_and_a_rate_limited_one_never_locks() {
    let repos = FakeRepos::default();
    let limiter = FakeLimiter {
        remaining: Arc::new(Mutex::new(2)),
    };
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: repos.clone(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: limiter.clone(),
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    let push = || {
        service.serve_git(
            GitCredential::RepoToken(created.token.clone()),
            &agent,
            request(GitEndpoint::Rpc(GitService::ReceivePack), b"pack"),
        )
    };

    let first = push().await.unwrap();
    assert!(matches!(push().await, Err(AgentGitError::RepoBusy)));
    drop(first);
    let locks_before = repos.lock_log.lock().unwrap().len();
    // Both window slots are spent; the next push is refused before the lock.
    assert!(matches!(push().await, Err(AgentGitError::PushRateLimited)));
    assert_eq!(repos.lock_log.lock().unwrap().len(), locks_before);
}

#[tokio::test]
async fn with_the_rollout_off_for_its_creator_the_agents_repo_is_closed_to_every_credential() {
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore::default(),
            admins: FakeAdmins {
                admins: HashSet::from([(TEAM, ADMIN.to_owned())]),
            },
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(false)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();

    let credentials = [
        GitCredential::RepoToken(created.token.clone()),
        GitCredential::User(MacroUserIdStr::try_from(ADMIN.to_owned()).unwrap()),
    ];
    for credential in credentials {
        for endpoint in [
            GitEndpoint::Rpc(GitService::UploadPack),
            GitEndpoint::Rpc(GitService::ReceivePack),
        ] {
            assert!(matches!(
                service
                    .serve_git(credential.clone(), &agent, request(endpoint, b""))
                    .await,
                // The same answer as a missing repo, so it reveals nothing.
                Err(AgentGitError::InvalidToken)
            ));
        }
    }
}

#[tokio::test]
async fn git_requests_past_the_replicas_or_the_repos_process_slots_are_refused_until_one_ends() {
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits {
                max_processes: 3,
                max_processes_per_repo: 2,
                max_fetch_request_bytes: 1024,
            },
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    let fetch = || {
        service.serve_git(
            GitCredential::RepoToken(created.token.clone()),
            &agent,
            request(GitEndpoint::Rpc(GitService::UploadPack), b"0000"),
        )
    };

    let first = fetch().await.unwrap();
    let second = fetch().await.unwrap();
    // The repo's two slots are taken while both responses stream.
    assert!(matches!(fetch().await, Err(AgentGitError::ServerBusy)));
    drop(first);
    let third = fetch().await.unwrap();
    drop((second, third));
    fetch().await.unwrap();
}

#[tokio::test]
async fn the_replicas_process_slots_are_shared_by_every_repo() {
    const OTHER_AGENT: &str = "macro|other-agent@example.com";
    let mut creators = invited_by_admin();
    creators.set(
        MacroUserIdStr::try_from(OTHER_AGENT.to_owned()).unwrap(),
        MacroUserIdStr::try_from(ADMIN.to_owned()).unwrap(),
    );
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators,
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits {
                max_processes: 1,
                max_processes_per_repo: 1,
                max_fetch_request_bytes: 1024,
            },
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let other = MacroUserIdStr::try_from(OTHER_AGENT.to_owned()).unwrap();
    let agent_token = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap()
        .token;
    let other_token = service
        .create_repo(other.clone(), TEAM, &seed())
        .await
        .unwrap()
        .token;

    let held = service
        .serve_git(
            GitCredential::RepoToken(agent_token),
            &agent,
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await
        .unwrap();
    let other_fetch = || {
        service.serve_git(
            GitCredential::RepoToken(other_token.clone()),
            &other,
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
    };
    assert!(matches!(
        other_fetch().await,
        Err(AgentGitError::ServerBusy)
    ));
    drop(held);
    other_fetch().await.unwrap();
}

#[tokio::test]
async fn a_fetch_request_body_past_its_cap_fails() {
    let backend = EchoBackend::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: backend.clone(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits {
                max_processes: 32,
                max_processes_per_repo: 4,
                max_fetch_request_bytes: 4,
            },
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    let fetch = |body: &'static [u8]| {
        service.serve_git(
            GitCredential::RepoToken(created.token.clone()),
            &agent,
            request(GitEndpoint::Rpc(GitService::UploadPack), body),
        )
    };

    fetch(b"0000").await.unwrap();
    // EchoBackend reads the whole body, so the cap surfaces as its failure.
    assert!(matches!(
        fetch(b"0032want").await,
        Err(AgentGitError::Internal(_))
    ));
}

#[tokio::test]
async fn a_new_repo_whose_row_cannot_be_written_leaves_no_directory() {
    let store = FakeStore::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos {
                fail_upsert: true,
                ..FakeRepos::default()
            },
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();

    assert!(matches!(
        service.create_repo(agent, TEAM, &seed()).await,
        Err(AgentGitError::Internal(_))
    ));
    assert!(store.repos.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_failed_row_write_keeps_a_directory_that_was_already_there() {
    let store = FakeStore::default();
    store.repos.lock().unwrap().insert(AGENT.to_owned());
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos {
                fail_upsert: true,
                ..FakeRepos::default()
            },
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();

    assert!(service.create_repo(agent, TEAM, &seed()).await.is_err());
    assert_eq!(
        *store.repos.lock().unwrap(),
        HashSet::from([AGENT.to_owned()])
    );
}

fn job_file(id: &str, status: &str) -> Vec<u8> {
    format!(
        "---\nversion: 2\nid: {id}\nlabel: job {id}\nstatus: {status}\n\
         queued_at: 2026-12-01T12:00:00Z\nupdated_at: 2026-12-01T12:01:00Z\nattempts: 0\n\
         answers: []\nreports: []\n---\ndo it\n"
    )
    .into_bytes()
}

#[tokio::test]
async fn the_job_index_follows_the_job_files_on_main_reading_only_what_changed() {
    let store = FakeStore::default();
    let repos = FakeRepos::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: repos.clone(),
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    // No repo yet: nothing to index.
    assert_eq!(
        service.index_jobs(&agent).await.unwrap(),
        crate::jobs::IndexOutcome::default()
    );
    service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    let put = |path: &str, contents: Vec<u8>| {
        store.files.lock().unwrap().insert(
            (AGENT.to_owned(), path.to_owned()),
            (contents, "agent".to_owned()),
        );
    };
    put(".jobs/a.md", job_file("a", "running"));
    put(".jobs/b.md", job_file("b", "queued"));
    put(".jobs/bad.md", b"not a job".to_vec());
    put("state/memory/notes.md", b"not a job".to_vec());

    let first = service.index_jobs(&agent).await.unwrap();
    assert_eq!((first.changed, first.invalid, first.removed), (2, 1, 0));
    let status = |job: &str| repos.jobs.lock().unwrap()[&(AGENT.to_owned(), job.to_owned())].status;
    assert_eq!(status("a"), crate::jobs::JobStatus::Running);

    // One job file changes and one goes: only those are touched.
    put(".jobs/a.md", job_file("a", "blocked"));
    store
        .files
        .lock()
        .unwrap()
        .remove(&(AGENT.to_owned(), ".jobs/b.md".to_owned()));
    let second = service.index_jobs(&agent).await.unwrap();
    assert_eq!((second.changed, second.invalid, second.removed), (1, 1, 1));
    assert_eq!(status("a"), crate::jobs::JobStatus::Blocked);
    assert!(
        !repos
            .jobs
            .lock()
            .unwrap()
            .contains_key(&(AGENT.to_owned(), "b".to_owned()))
    );

    // Nothing changed: no write at all.
    let writes = repos.job_writes.lock().unwrap().len();
    service.index_jobs(&agent).await.unwrap();
    assert_eq!(repos.job_writes.lock().unwrap().len(), writes);

    // A pass waits while the repo's lock is held (a push, another pass).
    let held = repos.lock_repo(&agent).await.unwrap();
    put(".jobs/c.md", job_file("c", "queued"));
    let waiting = service.index_jobs(&agent);
    tokio::pin!(waiting);
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(50), &mut waiting)
            .await
            .is_err()
    );
    drop(held);
    assert_eq!(waiting.await.unwrap().changed, 1);
}

#[tokio::test]
async fn a_push_says_when_git_is_done_and_a_fetch_does_not() {
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: FakeStore::default(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let created = service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    let fetched = service
        .serve_git(
            GitCredential::RepoToken(created.token.clone()),
            &agent,
            request(GitEndpoint::Rpc(GitService::UploadPack), b"want"),
        )
        .await
        .unwrap();
    assert!(fetched.pushed.is_none());

    let mut pushed = service
        .serve_git(
            GitCredential::RepoToken(created.token),
            &agent,
            request(GitEndpoint::Rpc(GitService::ReceivePack), b"pack"),
        )
        .await
        .unwrap();
    let finished = pushed.pushed.take().unwrap();
    // The echo backend holds the push until its body is read and dropped.
    while pushed.body.next().await.is_some() {}
    drop(pushed);
    tokio::time::timeout(std::time::Duration::from_secs(5), finished.wait())
        .await
        .unwrap();
}

type CloneService = AgentGitServiceImpl<
    FakeRepos,
    FakeStore,
    FakeAdmins,
    FakeLimiter,
    EchoBackend,
    agent_credentials::FakeAgentCreators,
    Rollout,
    crate::ports::NoVoiceCatalog,
>;

/// A service over one agent repo of [`TEAM`], whose admin is [`ADMIN`].
async fn clone_service(rollout: bool) -> (CloneService, FakeRepos, EchoBackend) {
    let repos = FakeRepos::default();
    let backend = EchoBackend::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: repos.clone(),
            store: FakeStore {
                repos: Arc::default(),
                size_bytes: 1_000,
                files: Arc::default(),
                created_files: Arc::default(),
            },
            admins: FakeAdmins {
                admins: HashSet::from([(TEAM, ADMIN.to_owned())]),
            },
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: backend.clone(),
            creators: invited_by_admin(),
            flags: Some(Rollout(rollout)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    service
        .create_repo(the_agent(), TEAM, &seed())
        .await
        .unwrap();
    (service, repos, backend)
}

/// [`AGENT`], whom [`ADMIN`] invited.
fn the_agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(AGENT.to_owned()).unwrap()
}

fn admin() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(ADMIN.to_owned()).unwrap()
}

fn clone_credential(token: &CloneToken) -> GitCredential {
    GitCredential::CloneToken(CloneToken::parse(token.expose().to_owned()).unwrap())
}

#[tokio::test]
async fn only_the_teams_admins_mint_a_clone_token_and_only_with_the_rollout_on() {
    let (service, repos, _) = clone_service(true).await;

    let minted = service
        .mint_clone_token(&admin(), &the_agent())
        .await
        .unwrap();
    assert!(minted.token.expose().starts_with("mct_"));
    let ttl = minted.expires_at - Utc::now();
    assert!(ttl > chrono::Duration::minutes(9) && ttl <= chrono::Duration::minutes(10));
    let tokens = repos.clone_tokens.lock().unwrap().clone();
    let (stored, minted_by) = tokens.get(minted.token.hash().as_str()).unwrap();
    assert_eq!(minted_by, ADMIN);
    assert_eq!(stored.agent_user_id.as_ref(), AGENT);
    assert!(stored.spent_at.is_none());

    let member = MacroUserIdStr::try_from(MEMBER.to_owned()).unwrap();
    assert!(matches!(
        service.mint_clone_token(&member, &the_agent()).await,
        Err(AgentGitError::NotFound)
    ));
    let missing = MacroUserIdStr::try_from("macro|nobody@example.com".to_owned()).unwrap();
    assert!(matches!(
        service.mint_clone_token(&admin(), &missing).await,
        Err(AgentGitError::NotFound)
    ));

    let (closed, closed_repos, _) = clone_service(false).await;
    assert!(matches!(
        closed.mint_clone_token(&admin(), &the_agent()).await,
        Err(AgentGitError::NotFound)
    ));
    assert!(closed_repos.clone_tokens.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_clone_token_reads_once_over_protocol_v0_and_never_pushes() {
    let (service, repos, backend) = clone_service(true).await;
    let minted = service
        .mint_clone_token(&admin(), &the_agent())
        .await
        .unwrap();
    let with_v2 = |endpoint| GitRequest {
        git_protocol: Some("version=2".to_owned()),
        ..request(endpoint, b"")
    };

    // A push is refused and leaves the token unspent.
    let push = service
        .serve_git(
            clone_credential(&minted.token),
            &the_agent(),
            request(GitEndpoint::InfoRefs(GitService::ReceivePack), b""),
        )
        .await;
    assert!(matches!(
        push,
        Err(AgentGitError::Forbidden(GitAccess::Push))
    ));

    // The advertisement does not spend it; the upload-pack does.
    for endpoint in [
        GitEndpoint::InfoRefs(GitService::UploadPack),
        GitEndpoint::InfoRefs(GitService::UploadPack),
        GitEndpoint::Rpc(GitService::UploadPack),
    ] {
        service
            .serve_git(
                clone_credential(&minted.token),
                &the_agent(),
                with_v2(endpoint),
            )
            .await
            .unwrap();
    }
    assert_eq!(*backend.protocols.lock().unwrap(), vec![None, None, None]);
    assert!(
        repos.clone_tokens.lock().unwrap()[minted.token.hash().as_str()]
            .0
            .spent_at
            .is_some()
    );

    for endpoint in [
        GitEndpoint::InfoRefs(GitService::UploadPack),
        GitEndpoint::Rpc(GitService::UploadPack),
    ] {
        let spent = service
            .serve_git(
                clone_credential(&minted.token),
                &the_agent(),
                with_v2(endpoint),
            )
            .await;
        // Its holder is told it was used.
        assert!(matches!(spent, Err(AgentGitError::CloneTokenUsed)));
    }

    // An admin's own credential still speaks v2.
    service
        .serve_git(
            GitCredential::User(admin()),
            &the_agent(),
            with_v2(GitEndpoint::InfoRefs(GitService::UploadPack)),
        )
        .await
        .unwrap();
    assert_eq!(
        backend.protocols.lock().unwrap().last().cloned().flatten(),
        Some("version=2".to_owned())
    );
}

#[tokio::test]
async fn a_clone_token_opens_only_its_own_repo_and_only_until_it_expires() {
    let (service, repos, _) = clone_service(true).await;
    let other = MacroUserIdStr::try_from("macro|other-agent@example.com".to_owned()).unwrap();
    service
        .create_repo(other.clone(), TEAM, &seed())
        .await
        .unwrap();
    let minted = service
        .mint_clone_token(&admin(), &the_agent())
        .await
        .unwrap();

    let wrong_repo = service
        .serve_git(
            clone_credential(&minted.token),
            &other,
            request(GitEndpoint::Rpc(GitService::UploadPack), b""),
        )
        .await;
    assert!(matches!(wrong_repo, Err(AgentGitError::InvalidToken)));

    repos
        .clone_tokens
        .lock()
        .unwrap()
        .get_mut(minted.token.hash().as_str())
        .unwrap()
        .0
        .expires_at = Utc::now() - chrono::Duration::seconds(1);
    let expired = service
        .serve_git(
            clone_credential(&minted.token),
            &the_agent(),
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await;
    assert!(matches!(expired, Err(AgentGitError::CloneTokenUsed)));

    let unknown = service
        .serve_git(
            clone_credential(&CloneToken::generate()),
            &the_agent(),
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await;
    assert!(matches!(unknown, Err(AgentGitError::InvalidToken)));
}

#[tokio::test]
async fn a_clone_token_stops_working_when_its_minter_is_no_longer_an_admin() {
    let (service, _, _) = clone_service(true).await;
    let minted = service
        .mint_clone_token(&admin(), &the_agent())
        .await
        .unwrap();
    // The same service, but ADMIN has been demoted.
    let demoted = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: service.adapters.repos.clone(),
            store: FakeStore {
                repos: Arc::default(),
                size_bytes: 1_000,
                files: Arc::default(),
                created_files: Arc::default(),
            },
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: crate::ports::NoVoiceCatalog,
        },
        RepoLimits {
            max_repo_size_bytes: 500_000_000,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );
    let refused = demoted
        .serve_git(
            clone_credential(&minted.token),
            &the_agent(),
            request(GitEndpoint::InfoRefs(GitService::UploadPack), b""),
        )
        .await;
    assert!(matches!(refused, Err(AgentGitError::InvalidToken)));
}

#[derive(Clone, Default)]
struct FakeVoices {
    voices: Vec<crate::voice::VoiceModel>,
    fail: bool,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl VoiceCatalog for FakeVoices {
    type Err = std::io::Error;

    async fn available_voices(&self) -> Result<Vec<crate::voice::VoiceModel>, std::io::Error> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.fail {
            return Err(std::io::Error::other("voice catalog unavailable"));
        }
        Ok(self.voices.clone())
    }
}

fn created_voice(store: &FakeStore, agent: &str) -> Option<VoiceConfig> {
    let files = store.created_files.lock().unwrap();
    let voice_file = files
        .get(agent)?
        .iter()
        .find(|file| file.path == VOICE_PATH)?;
    Some(serde_json::from_str(&voice_file.contents).unwrap())
}

#[tokio::test]
async fn new_repos_without_an_invite_voice_get_a_random_catalog_voice() {
    let catalog = FakeVoices {
        voices: vec![
            crate::voice::VoiceModel::parse("aura-2-celeste-es").unwrap(),
            crate::voice::VoiceModel::parse("aura-2-arcas-en").unwrap(),
            crate::voice::VoiceModel::parse("aura-2-orion-en").unwrap(),
            crate::voice::VoiceModel::parse("aura-2-thalia-en").unwrap(),
        ],
        fail: false,
        calls: Arc::default(),
    };
    let store = FakeStore::default();
    let picks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let picker_calls = Arc::clone(&picks);
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: catalog.clone(),
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    )
    .with_voice_index_picker(move |len| {
        assert_eq!(len, 3);
        picker_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    });

    let first_agent = MacroUserIdStr::try_from("macro|first@example.com".to_owned()).unwrap();
    let second_agent = MacroUserIdStr::try_from("macro|second@example.com".to_owned()).unwrap();
    let third_agent = MacroUserIdStr::try_from("macro|third@example.com".to_owned()).unwrap();

    service
        .create_repo(first_agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    service
        .ensure_repo(second_agent.clone(), TEAM, &seed(), RepoToken::generate())
        .await
        .unwrap();
    service
        .create_repo(third_agent.clone(), TEAM, &seed())
        .await
        .unwrap();

    assert_eq!(
        created_voice(&store, first_agent.as_ref())
            .unwrap()
            .model
            .as_str(),
        "aura-2-arcas-en"
    );
    assert_eq!(
        created_voice(&store, second_agent.as_ref())
            .unwrap()
            .model
            .as_str(),
        "aura-2-orion-en"
    );
    assert_eq!(
        created_voice(&store, third_agent.as_ref())
            .unwrap()
            .model
            .as_str(),
        "aura-2-thalia-en"
    );

    // Repeating create_repo on an already-created repo preserves its voice.
    service
        .create_repo(second_agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    assert_eq!(
        created_voice(&store, second_agent.as_ref())
            .unwrap()
            .model
            .as_str(),
        "aura-2-orion-en"
    );
}

#[tokio::test]
async fn explicit_invite_voice_is_preserved_without_querying_the_catalog() {
    let catalog = FakeVoices {
        voices: vec![crate::voice::VoiceModel::parse("aura-2-arcas-en").unwrap()],
        fail: true,
        calls: Arc::default(),
    };
    let store = FakeStore::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: catalog.clone(),
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );

    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let mut chosen = seed();
    chosen.voice = Some(crate::voice::VoiceModel::parse("aura-2-draco-en").unwrap());
    service
        .create_repo(agent.clone(), TEAM, &chosen)
        .await
        .unwrap();

    assert_eq!(
        created_voice(&store, agent.as_ref())
            .unwrap()
            .model
            .as_str(),
        "aura-2-draco-en"
    );
    assert_eq!(catalog.calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn voice_catalog_outage_leaves_voice_unset_without_failing_repo_creation() {
    let catalog = FakeVoices {
        voices: Vec::new(),
        fail: true,
        calls: Arc::default(),
    };
    let store = FakeStore::default();
    let service = AgentGitServiceImpl::new(
        AgentGitAdapters {
            repos: FakeRepos::default(),
            store: store.clone(),
            admins: FakeAdmins::default(),
            limiter: FakeLimiter {
                remaining: Arc::new(Mutex::new(30)),
            },
            backend: EchoBackend::default(),
            creators: invited_by_admin(),
            flags: Some(Rollout(true)),
            voices: catalog.clone(),
        },
        RepoLimits {
            max_repo_size_bytes: 500,
            git: GitProcessLimits::default(),
        },
        WORKSPACE_TEMPLATE,
    );

    let mut no_creator = seed();
    no_creator.creator_id = None;
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    assert!(matches!(
        service.create_repo(agent.clone(), TEAM, &no_creator).await,
        Err(AgentGitError::MissingCreator)
    ));
    assert_eq!(catalog.calls.load(std::sync::atomic::Ordering::SeqCst), 0);

    service
        .create_repo(agent.clone(), TEAM, &seed())
        .await
        .unwrap();
    assert_eq!(catalog.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(created_voice(&store, agent.as_ref()), None);
}
