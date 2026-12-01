//! Bare repos under a storage root, managed with the `git` CLI.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use macro_user_id::user_id::MacroUserIdStr;
use tokio::io::AsyncWriteExt;
use tracing::Instrument as _;
use uuid::Uuid;

use crate::domain::jobs::{DigestFile, DigestListing, JOBS_DIRECTORY, is_job_id};
use crate::domain::migrations::{
    MANIFEST_FILE, MIGRATIONS_DIRECTORY, ManifestFile, ManifestListing, MigrationNumber,
};
use crate::domain::ports::{MigrationStore, RepoStore};
use crate::domain::template::RenderedFile;
use crate::outbound::repo_directories::{RepoDirectories, git_command};

/// Branch every repo starts on.
const INITIAL_BRANCH: &str = "main";
/// Author of the initial commit.
const INITIAL_AUTHOR_NAME: &str = "Macro";
const INITIAL_AUTHOR_EMAIL: &str = "agents@macro.com";
const INITIAL_COMMIT_MESSAGE: &str = "Initial workspace";

/// Errors from [`BareRepoStore`].
#[derive(Debug, thiserror::Error)]
pub enum BareRepoStoreError {
    /// A filesystem operation failed.
    #[error("{action} {path}: {source}")]
    Io {
        /// What was attempted.
        action: &'static str,
        /// On which path.
        path: PathBuf,
        /// The error.
        source: std::io::Error,
    },
    /// A `git` command exited unsuccessfully.
    #[error("git {command} failed: {stderr}")]
    Git {
        /// The subcommand.
        command: &'static str,
        /// Its stderr.
        stderr: String,
    },
    /// The size walk task did not finish.
    #[error("repo size measurement did not finish: {0}")]
    SizeTask(#[from] tokio::task::JoinError),
}

fn io_error(
    action: &'static str,
    path: &Path,
) -> impl FnOnce(std::io::Error) -> BareRepoStoreError {
    let path = path.to_path_buf();
    move |source| BareRepoStoreError::Io {
        action,
        path,
        source,
    }
}

/// [`RepoStore`] on a directory (EFS in AWS, a docker volume locally).
#[derive(Debug, Clone)]
pub struct BareRepoStore {
    directories: RepoDirectories,
}

impl BareRepoStore {
    /// Repos live under `directories`' root, which must exist.
    pub fn new(directories: RepoDirectories) -> Self {
        Self { directories }
    }
}

/// One git subprocess, by subcommand, so a slow repo operation shows which
/// git call (or the filesystem under it) took the time.
fn git_span(command: &'static str) -> tracing::Span {
    tracing::info_span!(
        "agent_git.git",
        git.command = command,
        git.exit_code = tracing::field::Empty,
        otel.status_code = tracing::field::Empty,
    )
}

/// Record git's exit code on `span` (absent when a signal killed it), and
/// mark the span failed unless git succeeded.
fn record_git_exit(span: &tracing::Span, status: std::process::ExitStatus) {
    if let Some(code) = status.code() {
        span.record("git.exit_code", i64::from(code));
    }
    if !status.success() {
        span.record("otel.status_code", "ERROR");
    }
}

async fn run_git(
    command: &'static str,
    build: impl FnOnce(&mut tokio::process::Command),
) -> Result<(), BareRepoStoreError> {
    let mut git = git_command();
    build(&mut git);

    let span = git_span(command);
    let output = git
        .output()
        .instrument(span.clone())
        .await
        .map_err(|source| {
            span.record("otel.status_code", "ERROR");
            BareRepoStoreError::Io {
                action: "run git",
                path: PathBuf::from(command),
                source,
            }
        })?;

    record_git_exit(&span, output.status);
    if !output.status.success() {
        return Err(BareRepoStoreError::Git {
            command,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    Ok(())
}

/// Run git, feeding it `stdin`, and return its trimmed stdout.
async fn git_stdout(
    command: &'static str,
    stdin: Option<&[u8]>,
    build: impl FnOnce(&mut tokio::process::Command),
) -> Result<String, BareRepoStoreError> {
    let mut git = git_command();
    build(&mut git);
    git.stdin(if stdin.is_some() {
        std::process::Stdio::piped()
    } else {
        std::process::Stdio::null()
    })
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped());

    let io = |source| BareRepoStoreError::Io {
        action: "run git",
        path: PathBuf::from(command),
        source,
    };
    let span = git_span(command);
    let output = async {
        let mut child = git.spawn().map_err(io)?;
        if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(input).await.map_err(io)?;
        }
        child.wait_with_output().await.map_err(io)
    }
    .instrument(span.clone())
    .await
    .inspect_err(|_| {
        span.record("otel.status_code", "ERROR");
    })?;

    record_git_exit(&span, output.status);
    if !output.status.success() {
        return Err(BareRepoStoreError::Git {
            command,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The commit `main` points at.
async fn main_commit(repo: &Path) -> Result<String, BareRepoStoreError> {
    git_stdout("rev-parse", None, |git| {
        git.arg("--git-dir")
            .arg(repo)
            .args(["rev-parse", "--verify", "refs/heads/main^{commit}"]);
    })
    .await
}

/// How many times a server commit retries after a push moved `main` under it.
const COMMIT_ATTEMPTS: usize = 3;

/// Mode of a template file git records as executable.
const EXECUTABLE_MODE: u32 = 0o755;

/// Write the template's files into the scratch work tree.
async fn write_files(work_tree: &Path, files: &[RenderedFile]) -> Result<(), BareRepoStoreError> {
    for file in files {
        let path = work_tree.join(file.path);

        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(io_error("create template directory", parent))?;
        }

        tokio::fs::write(&path, &file.contents)
            .await
            .map_err(io_error("write template file", &path))?;
        if file.executable {
            tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(EXECUTABLE_MODE))
                .await
                .map_err(io_error("mark template file executable", &path))?;
        }
    }

    Ok(())
}

/// Write `files` into `work_tree` and commit them into `git_dir`.
async fn commit_template(
    git_dir: &Path,
    work_tree: &Path,
    files: &[RenderedFile],
) -> Result<(), BareRepoStoreError> {
    let bytes: usize = files.iter().map(|file| file.contents.len()).sum();
    let write_span = tracing::info_span!(
        "agent_git.repo.write_files",
        files = i64::try_from(files.len()).unwrap_or(i64::MAX),
        bytes = i64::try_from(bytes).unwrap_or(i64::MAX),
    );
    write_files(work_tree, files).instrument(write_span).await?;

    run_git("add", |git| {
        git.arg("--git-dir")
            .arg(git_dir)
            .arg("--work-tree")
            .arg(work_tree)
            .args(["add", "--all"]);
    })
    .await?;

    run_git("commit", |git| {
        git.arg("--git-dir")
            .arg(git_dir)
            .arg("--work-tree")
            .arg(work_tree)
            .args(["-c", &format!("user.name={INITIAL_AUTHOR_NAME}")])
            .args(["-c", &format!("user.email={INITIAL_AUTHOR_EMAIL}")])
            .args(["commit", "--quiet", "--message", INITIAL_COMMIT_MESSAGE]);
    })
    .await
}

/// Files the work-tree commit leaves in the git dir that a served bare repo
/// never reads.
const WORK_TREE_LEFTOVERS: [&str; 2] = ["index", "COMMIT_EDITMSG"];

/// Pack every object into one pack and drop what only the build used, so the
/// repo is a handful of files to publish.
async fn pack(git_dir: &Path) -> Result<(), BareRepoStoreError> {
    run_git("repack", |git| {
        git.arg("--git-dir")
            .arg(git_dir)
            .args(["repack", "-a", "-d", "--quiet"]);
    })
    .await?;
    for leftover in WORK_TREE_LEFTOVERS {
        let path = git_dir.join(leftover);
        match tokio::fs::remove_file(&path).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(BareRepoStoreError::Io {
                    action: "remove build leftover",
                    path,
                    source,
                });
            }
        }
    }
    Ok(())
}

/// Copy one scratch file onto the volume with its mode, synced before close:
/// on NFS a failed write can surface only at close, whose error is otherwise
/// lost, and a truncated pack renamed into place would never be rebuilt.
/// Read and written whole (the pack is about a megabyte): `fs::copy`
/// offloads to `copy_file_range`, which some filesystems serve far slower.
async fn publish_file(source: &Path, destination: &Path) -> Result<(), BareRepoStoreError> {
    let contents = tokio::fs::read(source)
        .await
        .map_err(io_error("read scratch file", source))?;
    let mode = tokio::fs::metadata(source)
        .await
        .map_err(io_error("read scratch file", source))?
        .permissions()
        .mode();
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(destination)
        .await
        .map_err(io_error("publish repo file", destination))?;
    file.write_all(&contents)
        .await
        .map_err(io_error("publish repo file", destination))?;
    file.sync_all()
        .await
        .map_err(io_error("publish repo file", destination))
}

/// Copy the directory tree `from` to `to`, which must not exist. Files keep
/// their permissions (packs are read-only).
async fn copy_tree(from: &Path, to: &Path) -> Result<(), BareRepoStoreError> {
    let mut pending = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((source, target)) = pending.pop() {
        tokio::fs::create_dir_all(&target)
            .await
            .map_err(io_error("create published directory", &target))?;
        let mut entries = tokio::fs::read_dir(&source)
            .await
            .map_err(io_error("read scratch directory", &source))?;
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(io_error("read scratch directory", &source))?
        {
            let path = entry.path();
            let destination = target.join(entry.file_name());
            let kind = entry
                .file_type()
                .await
                .map_err(io_error("read scratch entry", &path))?;
            if kind.is_dir() {
                pending.push((path, destination));
            } else {
                publish_file(&path, &destination).await?;
            }
        }
    }
    Ok(())
}

fn directory_size_bytes(path: &Path) -> std::io::Result<u64> {
    let mut total = 0;

    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let metadata = entry.metadata()?;

        if metadata.is_dir() {
            total += directory_size_bytes(&entry.path())?;
        } else {
            total += metadata.len();
        }
    }

    Ok(total)
}

impl RepoStore for BareRepoStore {
    type Err = BareRepoStoreError;

    /// Builds the repo on local scratch disk and publishes it to the storage
    /// volume as one pack: on EFS every file create, rename and unlink is a
    /// network round trip, and a work tree plus a loose object per template
    /// file cost thousands of them. Each phase is a child span
    /// (`agent_git.repo.staging`, `.init`, `.template`, `.pack`, `.publish`,
    /// `.cleanup`), each git call under it an `agent_git.git`, so a slow
    /// create shows which step, and which git call, took the time.
    #[tracing::instrument(name = "agent_git.repo.create", skip_all, fields(created = tracing::field::Empty), err)]
    async fn create_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        files: &[RenderedFile],
    ) -> Result<bool, BareRepoStoreError> {
        let repo_path = self.directories.repo_path(agent_user_id);

        if tokio::fs::try_exists(&repo_path)
            .await
            .map_err(io_error("check repo", &repo_path))?
        {
            tracing::Span::current().record("created", false);
            return Ok(false);
        }

        // Built on local disk, then copied under a scratch name on the volume
        // and renamed into place, so a half-built repo is never served and a
        // retry starts clean.
        let scratch = tempfile::Builder::new()
            .prefix("agent-git-")
            .tempdir()
            .map_err(io_error("create scratch directory", &std::env::temp_dir()))?;
        let git_dir = scratch.path().join("repo.git");
        let work_tree = scratch.path().join("work");
        let staging = self
            .directories
            .root()
            .join(format!(".staging-{}", Uuid::now_v7()));

        tokio::fs::create_dir_all(&work_tree)
            .instrument(tracing::info_span!("agent_git.repo.staging"))
            .await
            .map_err(io_error("create scratch work tree", &work_tree))?;

        let built = async {
            run_git("init", |git| {
                // No sample hooks or other template files: the repo is only
                // served, and each file is another write on the volume.
                git.args([
                    "init",
                    "--quiet",
                    "--bare",
                    "--template=",
                    "--initial-branch",
                    INITIAL_BRANCH,
                ])
                .arg(&git_dir);
            })
            .instrument(tracing::info_span!("agent_git.repo.init"))
            .await?;

            commit_template(&git_dir, &work_tree, files)
                .instrument(tracing::info_span!("agent_git.repo.template"))
                .await?;

            pack(&git_dir)
                .instrument(tracing::info_span!("agent_git.repo.pack"))
                .await?;

            async {
                let published = staging.join("repo.git");
                copy_tree(&git_dir, &published).await?;
                match tokio::fs::rename(&published, &repo_path).await {
                    Ok(()) => Ok(true),
                    // A concurrent create won the rename; its repo stands.
                    Err(_) if tokio::fs::try_exists(&repo_path).await.unwrap_or(false) => Ok(false),
                    Err(source) => Err(BareRepoStoreError::Io {
                        action: "move repo into place",
                        path: repo_path.clone(),
                        source,
                    }),
                }
            }
            .instrument(tracing::info_span!("agent_git.repo.publish"))
            .await
        }
        .await;

        let cleaned = async {
            let volume = match tokio::fs::remove_dir_all(&staging).await {
                Ok(()) => Ok(()),
                // A build that failed before publishing made nothing there.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(source) => Err(BareRepoStoreError::Io {
                    action: "remove staging directory",
                    path: staging.clone(),
                    source,
                }),
            };
            let local = tokio::fs::remove_dir_all(scratch.path())
                .await
                .map_err(io_error("remove scratch directory", scratch.path()));
            volume.and(local)
        }
        .instrument(tracing::info_span!("agent_git.repo.cleanup"))
        .await;

        let created = built?;
        // The repo is in place: a leftover scratch or staging directory is
        // never served, and failing here would leave the repo without its row.
        if let Err(error) = cleaned {
            tracing::warn!(error = %error, "repo published, but its build directories remain");
        }
        tracing::Span::current().record("created", created);
        Ok(created)
    }

    #[tracing::instrument(skip_all, err)]
    async fn delete_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), BareRepoStoreError> {
        let repo_path = self.directories.repo_path(agent_user_id);
        let tombstone = self
            .directories
            .root()
            .join(format!(".deleted-{}", Uuid::now_v7()));

        // Rename first so a partly removed repo is never served.
        match tokio::fs::rename(&repo_path, &tombstone).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(source) => {
                return Err(BareRepoStoreError::Io {
                    action: "retire repo",
                    path: repo_path,
                    source,
                });
            }
        }

        tokio::fs::remove_dir_all(&tombstone)
            .await
            .map_err(io_error("remove retired repo", &tombstone))
    }

    #[tracing::instrument(skip_all, err)]
    async fn repo_size_bytes(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<u64, BareRepoStoreError> {
        let repo_path = self.directories.repo_path(agent_user_id);
        let walked = repo_path.clone();

        tokio::task::spawn_blocking(move || directory_size_bytes(&walked))
            .await?
            .map_err(io_error("measure repo", &repo_path))
    }

    #[tracing::instrument(skip_all, fields(path = %path), err)]
    async fn read_file(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        path: &str,
    ) -> Result<Option<Vec<u8>>, BareRepoStoreError> {
        let repo = self.directories.repo_path(agent_user_id);
        let Some(entry) = tree_entry(&repo, path).await? else {
            return Ok(None);
        };
        if entry.mode != REGULAR_FILE_MODE {
            return Ok(None);
        }

        let output = git_command()
            .arg("--git-dir")
            .arg(&repo)
            .args(["cat-file", "blob", &entry.object])
            .output()
            .await
            .map_err(io_error("read file", &repo))?;
        if !output.status.success() {
            return Err(BareRepoStoreError::Git {
                command: "cat-file",
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }

        Ok(Some(output.stdout))
    }

    #[tracing::instrument(name = "agent_git.job_digests", skip_all, fields(files = tracing::field::Empty), err)]
    async fn job_digests(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<DigestListing>, BareRepoStoreError> {
        let repo = self.directories.repo_path(agent_user_id);
        // A repo with no main yet has nothing to index.
        let Ok(commit_sha) = main_commit(&repo).await else {
            return Ok(None);
        };
        // Read at that commit, so the listing and its sha agree even if a
        // push lands meanwhile.
        let listed = git_stdout("ls-tree", None, |git| {
            git.arg("--git-dir").arg(&repo).args([
                "ls-tree",
                "--full-tree",
                &commit_sha,
                "--",
                &format!("{JOBS_DIRECTORY}/"),
            ]);
        })
        .await?;
        let files = digest_files(&listed);
        tracing::Span::current().record("files", files.len());
        Ok(Some(DigestListing { commit_sha, files }))
    }

    async fn read_blob(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        blob_sha: &str,
    ) -> Result<Vec<u8>, BareRepoStoreError> {
        let repo = self.directories.repo_path(agent_user_id);
        let output = git_command()
            .arg("--git-dir")
            .arg(&repo)
            .args(["cat-file", "blob", blob_sha])
            .output()
            .await
            .map_err(io_error("read blob", &repo))?;
        if !output.status.success() {
            return Err(BareRepoStoreError::Git {
                command: "cat-file",
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        Ok(output.stdout)
    }

    /// Builds the commit with plumbing on a private index, never a work
    /// tree, so nothing the agent committed (symlinks included) is ever
    /// checked out or followed. `update-ref` with the old value is a
    /// compare-and-swap: a push that lands first is kept and the commit is
    /// rebuilt on top of it.
    #[tracing::instrument(skip_all, fields(path = %path, attempts = tracing::field::Empty), err)]
    async fn commit_file(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        path: &str,
        contents: &[u8],
        message: &str,
    ) -> Result<(), BareRepoStoreError> {
        self.commit_paths(agent_user_id, &[(path, contents)], message)
            .await
            .map(|_| ())
    }
}

impl BareRepoStore {
    /// Commit `files` to `main` in one commit, as in [`RepoStore::commit_file`];
    /// `None` when every file already had its contents.
    async fn commit_paths(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        files: &[(&str, &[u8])],
        message: &str,
    ) -> Result<Option<String>, BareRepoStoreError> {
        let repo = self.directories.repo_path(agent_user_id);
        let index = self
            .directories
            .root()
            .join(format!(".index-{}", Uuid::now_v7()));

        let committed = async {
            let mut blobs = Vec::with_capacity(files.len());
            for (path, contents) in files {
                let blob = git_stdout("hash-object", Some(contents), |git| {
                    git.arg("--git-dir")
                        .arg(&repo)
                        .args(["hash-object", "-w", "--stdin"]);
                })
                .await?;
                blobs.push((*path, blob));
            }

            for attempt in 1..=COMMIT_ATTEMPTS {
                tracing::Span::current().record("attempts", attempt);
                let parent = main_commit(&repo).await?;

                let mut unchanged = true;
                for (path, blob) in &blobs {
                    let current = tree_entry(&repo, path).await?;
                    if !current.is_some_and(|entry| {
                        entry.mode == REGULAR_FILE_MODE && &entry.object == blob
                    }) {
                        unchanged = false;
                        break;
                    }
                }
                if unchanged {
                    return Ok(None);
                }

                let indexed = |git: &mut tokio::process::Command| {
                    git.env("GIT_INDEX_FILE", &index)
                        .arg("--git-dir")
                        .arg(&repo);
                };
                git_stdout("read-tree", None, |git| {
                    indexed(git);
                    git.args(["read-tree", &parent]);
                })
                .await?;
                for (path, blob) in &blobs {
                    // Without `--replace`, a path whose parent is a file or
                    // symlink in the tree is refused instead of replaced.
                    git_stdout("update-index", None, |git| {
                        indexed(git);
                        git.args([
                            "update-index",
                            "--add",
                            "--cacheinfo",
                            &format!("{REGULAR_FILE_MODE},{blob},{path}"),
                        ]);
                    })
                    .await?;
                }
                let tree = git_stdout("write-tree", None, |git| {
                    indexed(git);
                    git.arg("write-tree");
                })
                .await?;
                let commit = git_stdout("commit-tree", None, |git| {
                    git.arg("--git-dir")
                        .arg(&repo)
                        .args(["-c", &format!("user.name={INITIAL_AUTHOR_NAME}")])
                        .args(["-c", &format!("user.email={INITIAL_AUTHOR_EMAIL}")])
                        .args(["commit-tree", &tree, "-p", &parent, "-m", message]);
                })
                .await?;

                let swapped = git_stdout("update-ref", None, |git| {
                    git.arg("--git-dir").arg(&repo).args([
                        "update-ref",
                        "refs/heads/main",
                        &commit,
                        &parent,
                    ]);
                })
                .await;
                // git exits 128 for a lost swap and for real failures alike;
                // only a moved `main` is worth another attempt.
                let Err(error) = swapped else {
                    return Ok(Some(commit));
                };
                if main_commit(&repo).await? == parent {
                    return Err(error);
                }
            }

            Err(BareRepoStoreError::Git {
                command: "update-ref",
                stderr: "main kept moving during the server commit".to_owned(),
            })
        }
        .await;

        match tokio::fs::remove_file(&index).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(error = ?error, "could not remove a server commit's index")
            }
        }

        committed
    }
}

impl MigrationStore for BareRepoStore {
    type Err = BareRepoStoreError;

    #[tracing::instrument(name = "agent_git.migration_manifests", skip_all, fields(files = tracing::field::Empty), err)]
    async fn migration_manifests(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<ManifestListing>, BareRepoStoreError> {
        let repo = self.directories.repo_path(agent_user_id);
        // A repo with no main yet has nothing to index.
        let Ok(commit_sha) = main_commit(&repo).await else {
            return Ok(None);
        };
        // Read at that commit, so the listing and its sha agree even if a
        // push lands meanwhile.
        let listed = git_stdout("ls-tree", None, |git| {
            git.arg("--git-dir").arg(&repo).args([
                "ls-tree",
                "-r",
                "--full-tree",
                &commit_sha,
                "--",
                &format!("{MIGRATIONS_DIRECTORY}/"),
            ]);
        })
        .await?;
        let files = manifest_files(&listed);
        tracing::Span::current().record("files", files.len());
        Ok(Some(ManifestListing { commit_sha, files }))
    }

    async fn read_file(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        path: &str,
    ) -> Result<Option<Vec<u8>>, BareRepoStoreError> {
        RepoStore::read_file(self, agent_user_id, path).await
    }

    async fn read_blob(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        blob_sha: &str,
    ) -> Result<Vec<u8>, BareRepoStoreError> {
        RepoStore::read_blob(self, agent_user_id, blob_sha).await
    }

    #[tracing::instrument(skip_all, fields(files = files.len(), attempts = tracing::field::Empty), err)]
    async fn commit_files(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        files: &[(String, Vec<u8>)],
        message: &str,
    ) -> Result<Option<String>, BareRepoStoreError> {
        let files: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(path, contents)| (path.as_str(), contents.as_slice()))
            .collect();
        self.commit_paths(agent_user_id, &files, message).await
    }
}

/// Mode git records for a regular, non-executable file.
const REGULAR_FILE_MODE: &str = "100644";

/// One entry of `main`'s tree.
struct TreeEntry {
    mode: String,
    object: String,
}

/// The entry at `path` on `main`, if any; a symlinked parent directory is
/// not followed, so its children are missing.
/// The job digests in `ls-tree` output of `state/jobs/`: regular files
/// named `<job id>.json` directly in it, nothing nested and nothing else.
fn digest_files(listed: &str) -> Vec<DigestFile> {
    let prefix = format!("{JOBS_DIRECTORY}/");
    listed
        .lines()
        .filter_map(|line| {
            // `<mode> <type> <object>\t<path>`
            let (meta, path) = line.split_once('\t')?;
            let mut fields = meta.split(' ');
            let (Some(mode), Some("blob"), Some(object)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return None;
            };
            if mode != REGULAR_FILE_MODE {
                return None;
            }
            let job_id = path.strip_prefix(&prefix)?.strip_suffix(".json")?;
            is_job_id(job_id).then(|| DigestFile {
                job_id: job_id.to_owned(),
                blob_sha: object.to_owned(),
            })
        })
        .collect()
}

/// The manifests in `ls-tree -r` output of `.migrations/`: regular files at
/// `.migrations/<NN>/MIGRATION.md` whose folder is a migration number.
fn manifest_files(listed: &str) -> Vec<ManifestFile> {
    let prefix = format!("{MIGRATIONS_DIRECTORY}/");
    let suffix = format!("/{MANIFEST_FILE}");
    listed
        .lines()
        .filter_map(|line| {
            // `<mode> <type> <object>\t<path>`
            let (meta, path) = line.split_once('\t')?;
            let mut fields = meta.split(' ');
            let (Some(mode), Some("blob"), Some(object)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return None;
            };
            if mode != REGULAR_FILE_MODE {
                return None;
            }
            let folder = path.strip_prefix(&prefix)?.strip_suffix(&suffix)?;
            let number = MigrationNumber::from_folder(folder).ok()?;
            Some(ManifestFile {
                number,
                blob_sha: object.to_owned(),
            })
        })
        .collect()
}

async fn tree_entry(repo: &Path, path: &str) -> Result<Option<TreeEntry>, BareRepoStoreError> {
    let listed = git_stdout("ls-tree", None, |git| {
        git.arg("--git-dir").arg(repo).args([
            "ls-tree",
            "--full-tree",
            "refs/heads/main",
            "--",
            path,
        ]);
    })
    .await?;

    // `<mode> <type> <object>\t<path>`; empty when the path is missing.
    let Some((meta, listed_path)) = listed.split_once('\t') else {
        return Ok(None);
    };
    let mut fields = meta.split(' ');
    match (fields.next(), fields.next(), fields.next()) {
        (Some(mode), Some(_), Some(object)) if listed_path == path => Ok(Some(TreeEntry {
            mode: mode.to_owned(),
            object: object.to_owned(),
        })),
        _ => Ok(None),
    }
}
