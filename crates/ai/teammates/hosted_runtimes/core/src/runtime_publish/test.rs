use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use super::*;

/// The bucket in memory, as CI's key sees it: what isn't there is missing.
#[derive(Default)]
struct Bucket {
    objects: Mutex<BTreeMap<String, Vec<u8>>>,
    /// Archives by commit, uncompressed: what `same_archive` compares.
    tars: Mutex<BTreeMap<String, Vec<u8>>>,
    /// Keys another run creates just before this one tries them.
    raced: Mutex<BTreeMap<String, Vec<u8>>>,
    /// Keys that exist but can't be read back.
    unreadable: Mutex<BTreeSet<String>>,
    /// Every patch of every line is released.
    endless: AtomicBool,
}

impl Bucket {
    fn put(&self, key: &str, bytes: impl Into<Vec<u8>>) {
        self.objects
            .lock()
            .unwrap()
            .insert(key.to_owned(), bytes.into());
    }

    fn get(&self, key: &str) -> Option<Vec<u8>> {
        if self.unreadable.lock().unwrap().contains(key) {
            return None;
        }
        self.objects.lock().unwrap().get(key).cloned()
    }

    fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }
}

impl ReleaseBucket for Bucket {
    async fn release(&self, version: &Version) -> Result<Option<RuntimeRelease>, BucketError> {
        if self.endless.load(Ordering::SeqCst) {
            let source = source(1, "4.0.0", "endless");
            let record = record_of(&source, &built_bytes(&source, "endless"), version);
            return Ok(Some(read_published(version, &record.to_bytes())?));
        }
        Ok(self
            .get(&release_key(version))
            .map(|bytes| read_published(version, &bytes))
            .transpose()?)
    }

    async fn contract(&self, major: u64) -> Result<Option<PinnedContract>, BucketError> {
        Ok(self
            .get(&contract_key(major))
            .map(|bytes| serde_json::from_slice(&bytes).unwrap()))
    }

    async fn create(&self, key: &str, body: ObjectBody) -> Result<Created, BucketError> {
        if let Some(bytes) = self.raced.lock().unwrap().remove(key) {
            self.put(key, bytes);
        }
        let mut objects = self.objects.lock().unwrap();
        if objects.contains_key(key) || self.unreadable.lock().unwrap().contains(key) {
            return Ok(Created::Exists);
        }
        let bytes = match body {
            ObjectBody::Bytes(bytes) => bytes,
            ObjectBody::File(path) => std::fs::read(path).unwrap(),
        };
        objects.insert(key.to_owned(), bytes);
        Ok(Created::Created)
    }

    async fn digest(&self, key: &str) -> Result<Option<Sha256Hex>, BucketError> {
        Ok(self.get(key).map(|bytes| sha256(&bytes)))
    }

    async fn read(&self, key: &str) -> Result<Option<Vec<u8>>, BucketError> {
        Ok(self.get(key))
    }

    async fn same_archive(&self, source: &SourceSha, tar: &Path) -> Result<bool, BucketError> {
        Ok(self.tars.lock().unwrap().get(source.as_str()) == Some(&std::fs::read(tar).unwrap()))
    }
}

/// `main` as a line of commits, oldest first.
struct History(Vec<String>);

impl SourceHistory for History {
    async fn descends(
        &self,
        ancestor: &SourceSha,
        descendant: &str,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync + 'static>> {
        let at = |sha: &str| self.0.iter().position(|commit| commit == sha);
        let Some(old) = at(ancestor.as_str()) else {
            return Ok(false);
        };
        Ok(match descendant {
            "main" => true,
            sha => at(sha).is_some_and(|new| new >= old),
        })
    }
}

fn sha256(bytes: &[u8]) -> Sha256Hex {
    Sha256Hex::try_from(hex::encode(Sha256::digest(bytes))).unwrap()
}

fn commit(n: u8) -> SourceSha {
    SourceSha::try_from(format!("{n:02x}").repeat(20)).unwrap()
}

fn main_line(commits: u8) -> History {
    History((1..=commits).map(|n| commit(n).to_string()).collect())
}

fn contract(n: u8) -> Sha256Hex {
    Sha256Hex::try_from(format!("{n:02x}").repeat(32)).unwrap()
}

fn drv(name: &str) -> DrvPath {
    DrvPath::try_from(format!("/nix/store/{name}-macro-agent-runtime.drv")).unwrap()
}

fn source(sha: u8, package: &str, derivation: &str) -> ReleaseSource {
    ReleaseSource {
        sha: commit(sha),
        package: PackageVersion::parse(package).unwrap(),
        drv: drv(derivation),
        contract: contract(1),
    }
}

/// A bundle built from `source` whose archive holds `content`.
fn built(dir: &Path, source: &ReleaseSource, content: &str) -> BuiltBundle {
    let tar = dir.join(format!("{}-{content}.tar", source.sha));
    let archive = dir.join(format!("{}-{content}.tar.zst", source.sha));
    std::fs::write(&tar, content).unwrap();
    // A stand-in for zstd: other bytes than the tar, the same for the same content.
    std::fs::write(&archive, format!("zstd:{content}")).unwrap();
    let digest = sha256(format!("zstd:{content}").as_bytes());
    let manifest = BundleManifest {
        version: source.sha.clone(),
        digest,
        muppet_api: 11,
        teammate_version: source.package.version().to_string(),
        muppet_version: "11.0.0".into(),
        sdk_version: "0.7.0".into(),
        observability_version: "0.3.0".into(),
    };
    BuiltBundle {
        manifest_bytes: format!("{{\"version\":\"{}\"}}\n", source.sha).into_bytes(),
        manifest,
        archive,
        tar,
    }
}

/// A bundle's manifest for `content`, with no files: enough for a record.
fn built_bytes(source: &ReleaseSource, content: &str) -> BuiltBundle {
    BuiltBundle {
        manifest: BundleManifest {
            version: source.sha.clone(),
            digest: sha256(format!("zstd:{content}").as_bytes()),
            muppet_api: 11,
            teammate_version: source.package.version().to_string(),
            muppet_version: "11.0.0".into(),
            sdk_version: "0.7.0".into(),
            observability_version: "0.3.0".into(),
        },
        manifest_bytes: Vec::new(),
        archive: PathBuf::new(),
        tar: PathBuf::new(),
    }
}

/// What a run publishes into `bucket`: the plan, then the build.
async fn run(
    publisher: &Publisher<&Bucket, &History>,
    dir: &Path,
    source: &ReleaseSource,
    content: &str,
) -> Result<Published, PublishError> {
    match publisher.plan(source).await? {
        Plan::Released { version, reason } => Ok(Published::Released { version, reason }),
        Plan::Build { .. } => {
            publisher
                .publish(source, &built(dir, source, content))
                .await
        }
    }
}

impl ReleaseBucket for &Bucket {
    fn release(
        &self,
        version: &Version,
    ) -> impl Future<Output = Result<Option<RuntimeRelease>, BucketError>> + Send {
        (*self).release(version)
    }
    fn contract(
        &self,
        major: u64,
    ) -> impl Future<Output = Result<Option<PinnedContract>, BucketError>> + Send {
        (*self).contract(major)
    }
    fn create(
        &self,
        key: &str,
        body: ObjectBody,
    ) -> impl Future<Output = Result<Created, BucketError>> + Send {
        (*self).create(key, body)
    }
    fn digest(
        &self,
        key: &str,
    ) -> impl Future<Output = Result<Option<Sha256Hex>, BucketError>> + Send {
        (*self).digest(key)
    }
    fn read(&self, key: &str) -> impl Future<Output = Result<Option<Vec<u8>>, BucketError>> + Send {
        (*self).read(key)
    }
    fn same_archive(
        &self,
        source: &SourceSha,
        tar: &Path,
    ) -> impl Future<Output = Result<bool, BucketError>> + Send {
        (*self).same_archive(source, tar)
    }
}

impl SourceHistory for &History {
    fn descends(
        &self,
        ancestor: &SourceSha,
        descendant: &str,
    ) -> impl Future<Output = Result<bool, Box<dyn std::error::Error + Send + Sync + 'static>>> + Send
    {
        (*self).descends(ancestor, descendant)
    }
}

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

#[tokio::test]
async fn the_first_release_of_a_line_takes_the_package_version_and_pins_its_contract() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(1);
    let publisher = Publisher::new(&bucket, &history);
    let source = source(1, "4.0.0", "a");

    let published = run(&publisher, dir.path(), &source, "one").await.unwrap();

    assert_eq!(
        published,
        Published::Created {
            version: version("4.0.0")
        }
    );
    let record: serde_json::Value = serde_json::from_slice(
        &bucket
            .get("agent-runtime-bundles/releases/4.0.0.json")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        record,
        serde_json::json!({
            "digest": sha256(b"zstd:one").as_str(),
            "drvPath": "/nix/store/a-macro-agent-runtime.drv",
            "major": 4,
            "muppetApi": 11,
            "packages": {"muppet": "11.0.0", "observability": "0.3.0", "sdk": "0.7.0", "teammate": "4.0.0"},
            "sourceSha": commit(1).as_str(),
            "templateContract": contract(1).as_str(),
            "version": "4.0.0",
        })
    );
    assert_eq!(
        bucket.get(&contract_key(4)).unwrap(),
        PinnedContract {
            major: 4,
            template_contract: contract(1)
        }
        .to_bytes()
    );
    assert_eq!(
        bucket.keys(),
        vec![
            format!("agent-runtime-bundles/{}/manifest.json", commit(1)),
            format!("agent-runtime-bundles/{}/runtime.tar.zst", commit(1)),
            "agent-runtime-bundles/contracts/4.json".to_owned(),
            "agent-runtime-bundles/releases/4.0.0.json".to_owned(),
        ]
    );
}

#[tokio::test]
async fn each_new_runtime_takes_the_next_patch_and_a_revert_is_released_again() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(12);
    let publisher = Publisher::new(&bucket, &history);
    // Ten releases, so the search gallops and bisects.
    for n in 1..=10u8 {
        let content = format!("build-{n}");
        let derivation = format!("d{n}");
        let published = run(
            &publisher,
            dir.path(),
            &source(n, "4.1.3", &derivation),
            &content,
        )
        .await
        .unwrap();
        assert_eq!(
            published,
            Published::Created {
                version: Version::new(4, 1, 3 + u64::from(n) - 1)
            }
        );
    }
    // A revert to the first runtime, on a later commit, is the newest again.
    let published = run(
        &publisher,
        dir.path(),
        &source(11, "4.1.3", "d1"),
        "build-1",
    )
    .await
    .unwrap();
    assert_eq!(
        published,
        Published::Created {
            version: version("4.1.13")
        }
    );
}

#[tokio::test]
async fn a_runtime_the_newest_release_already_is_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(4);
    let publisher = Publisher::new(&bucket, &history);
    run(&publisher, dir.path(), &source(1, "4.0.0", "a"), "one")
        .await
        .unwrap();
    bucket
        .tars
        .lock()
        .unwrap()
        .insert(commit(1).to_string(), b"one".to_vec());
    let before = bucket.keys();

    // The same derivation: known before any build.
    assert_eq!(
        publisher.plan(&source(2, "4.0.0", "a")).await.unwrap(),
        Plan::Released {
            version: version("4.0.0"),
            reason: AlreadyReleased::SameDerivation
        }
    );
    // Another derivation that builds the same archive bytes.
    let same_digest = source(3, "4.0.0", "b");
    let bundle = built(dir.path(), &same_digest, "one");
    assert_eq!(
        publisher.publish(&same_digest, &bundle).await.unwrap(),
        Published::Released {
            version: version("4.0.0"),
            reason: AlreadyReleased::SameDigest
        }
    );
    // The same archive, compressed to other bytes.
    let recompressed = source(4, "4.0.0", "c");
    let mut bundle = built(dir.path(), &recompressed, "one");
    std::fs::write(&bundle.archive, "other zstd").unwrap();
    bundle.manifest.digest = sha256(b"other zstd");
    assert_eq!(
        publisher.publish(&recompressed, &bundle).await.unwrap(),
        Published::Released {
            version: version("4.0.0"),
            reason: AlreadyReleased::SameArchive
        }
    );
    assert_eq!(bucket.keys(), before);
}

#[tokio::test]
async fn a_patch_another_run_took_is_skipped_for_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(3);
    let publisher = Publisher::new(&bucket, &history);
    run(&publisher, dir.path(), &source(1, "4.0.0", "a"), "one")
        .await
        .unwrap();
    // While this run builds commit 3, a run of commit 2 releases 4.0.1.
    let earlier = source(2, "4.0.0", "b");
    let earlier_record = record_of(
        &earlier,
        &built(dir.path(), &earlier, "two"),
        &version("4.0.1"),
    );
    bucket.raced.lock().unwrap().insert(
        "agent-runtime-bundles/releases/4.0.1.json".into(),
        earlier_record.to_bytes(),
    );

    let published = run(&publisher, dir.path(), &source(3, "4.0.0", "c"), "three")
        .await
        .unwrap();

    assert_eq!(
        published,
        Published::Created {
            version: version("4.0.2")
        }
    );
}

#[tokio::test]
async fn an_older_commit_cant_release_after_a_newer_one() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(2);
    let publisher = Publisher::new(&bucket, &history);
    run(&publisher, dir.path(), &source(2, "4.0.0", "b"), "two")
        .await
        .unwrap();

    let error = run(&publisher, dir.path(), &source(1, "4.0.0", "a"), "one")
        .await
        .unwrap_err();

    assert!(
        matches!(error, PublishError::OlderThanRelease { ref version, .. } if *version == Version::new(4, 0, 0)),
        "{error}"
    );
    // And a commit not on main releases nothing at all.
    let error = run(&publisher, dir.path(), &source(9, "4.0.0", "z"), "nine")
        .await
        .unwrap_err();
    assert!(matches!(error, PublishError::NotOnMain(_)), "{error}");
}

#[tokio::test]
async fn a_new_template_contract_needs_a_new_major() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(3);
    let publisher = Publisher::new(&bucket, &history);
    run(&publisher, dir.path(), &source(1, "4.0.0", "a"), "one")
        .await
        .unwrap();
    let changed = ReleaseSource {
        contract: contract(2),
        ..source(2, "4.0.0", "b")
    };

    let error = run(&publisher, dir.path(), &changed, "two")
        .await
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "packages/teammate/package.json: the template contract changed without a major bump (major 4 was released with another starter template dependency set or muppetApi); set \"version\" to 5.0.0"
    );
    // The next major pins the new contract.
    let next = ReleaseSource {
        contract: contract(2),
        ..source(3, "5.0.0", "c")
    };
    assert_eq!(
        run(&publisher, dir.path(), &next, "three").await.unwrap(),
        Published::Created {
            version: version("5.0.0")
        }
    );
}

#[tokio::test]
async fn a_bundle_key_with_other_bytes_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(1);
    let publisher = Publisher::new(&bucket, &history);
    let source = source(1, "4.0.0", "a");
    bucket.put(
        &bundle_key(&source.sha, "runtime.tar.zst"),
        b"something else".to_vec(),
    );

    let error = run(&publisher, dir.path(), &source, "one")
        .await
        .unwrap_err();

    assert!(matches!(error, PublishError::Conflicting(_)), "{error}");
    assert!(
        bucket
            .get("agent-runtime-bundles/releases/4.0.0.json")
            .is_none()
    );
}

#[tokio::test]
async fn a_bundle_of_another_commit_or_version_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(2);
    let publisher = Publisher::new(&bucket, &history);
    let source = source(1, "4.0.0", "a");
    let mut bundle = built(dir.path(), &source, "one");
    bundle.manifest.teammate_version = "3.9.0".into();

    let error = publisher.publish(&source, &bundle).await.unwrap_err();

    assert_eq!(
        error.to_string(),
        "the built runtime's @macro-inc/teammate version is 3.9.0, not 4.0.0"
    );
    assert!(bucket.keys().is_empty());
}

#[test]
fn inputs_are_checked_where_they_are_read() {
    assert!(PackageVersion::parse("4.0.0").is_ok());
    for text in ["4.0", "4.0.0-rc.1", "4.0.0+build", "v4.0.0"] {
        assert!(PackageVersion::parse(text).is_err(), "{text}");
    }
    assert!(SourceSha::try_from("ABC".repeat(14)[..40].to_owned()).is_err());
    assert!(Sha256Hex::try_from("0".repeat(63)).is_err());
    assert!(DrvPath::try_from("/nix/store/a/b.drv".to_owned()).is_err());
    assert!(DrvPath::try_from("/nix/store/x-runtime.drv".to_owned()).is_ok());
}

#[tokio::test]
async fn a_patch_another_run_released_with_the_same_archive_is_this_release() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(2);
    let publisher = Publisher::new(&bucket, &history);
    let source = source(2, "4.0.0", "b");
    // Another run of the same commit wins 4.0.0 with the same archive.
    let theirs = record_of(&source, &built_bytes(&source, "two"), &version("4.0.0"));
    bucket.raced.lock().unwrap().insert(
        "agent-runtime-bundles/releases/4.0.0.json".into(),
        theirs.to_bytes(),
    );

    let published = run(&publisher, dir.path(), &source, "two").await.unwrap();

    assert_eq!(
        published,
        Published::Released {
            version: version("4.0.0"),
            reason: AlreadyReleased::ReleasedByAnotherRun
        }
    );
}

#[tokio::test]
async fn a_run_gives_up_after_other_runs_take_every_patch_it_tries() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(8);
    let publisher = Publisher::new(&bucket, &history);
    for patch in 0..MAX_CLAIMS {
        let theirs = source(1 + patch as u8, "4.0.0", "x");
        let record = record_of(
            &theirs,
            &built_bytes(&theirs, &format!("theirs-{patch}")),
            &Version::new(4, 0, patch),
        );
        bucket.raced.lock().unwrap().insert(
            format!("agent-runtime-bundles/releases/4.0.{patch}.json"),
            record.to_bytes(),
        );
    }

    let error = run(&publisher, dir.path(), &source(8, "4.0.0", "mine"), "mine")
        .await
        .unwrap_err();

    assert_eq!(error.to_string(), "no free patch in 4.0 after 5 attempts");
}

#[tokio::test]
async fn a_contract_another_run_pinned_first_must_match() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(1);
    let publisher = Publisher::new(&bucket, &history);
    bucket.raced.lock().unwrap().insert(
        contract_key(4),
        PinnedContract {
            major: 4,
            template_contract: contract(9),
        }
        .to_bytes(),
    );

    let error = run(&publisher, dir.path(), &source(1, "4.0.0", "a"), "one")
        .await
        .unwrap_err();

    assert!(
        matches!(error, PublishError::ContractChanged { major: 4 }),
        "{error}"
    );
    assert!(
        bucket
            .get("agent-runtime-bundles/releases/4.0.0.json")
            .is_none()
    );
}

#[tokio::test]
async fn a_key_that_exists_but_cant_be_read_is_never_taken_as_missing() {
    let dir = tempfile::tempdir().unwrap();
    let bucket = Bucket::default();
    let history = main_line(1);
    let publisher = Publisher::new(&bucket, &history);
    bucket.unreadable.lock().unwrap().insert(contract_key(4));

    let error = run(&publisher, dir.path(), &source(1, "4.0.0", "a"), "one")
        .await
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "agent-runtime-bundles/contracts/4.json exists but can't be read"
    );
    assert!(
        bucket
            .get("agent-runtime-bundles/releases/4.0.0.json")
            .is_none()
    );
}

#[tokio::test]
async fn a_line_with_too_many_patches_is_refused() {
    let bucket = Bucket::default();
    bucket.endless.store(true, Ordering::SeqCst);
    let history = main_line(1);
    let publisher = Publisher::new(&bucket, &history);

    let error = publisher.plan(&source(1, "4.0.0", "a")).await.unwrap_err();

    assert_eq!(error.to_string(), "4.0 has more than 100000 releases");
}

#[test]
fn a_record_without_its_contract_or_packages_is_not_one_this_workflow_wrote() {
    let source = source(1, "4.0.0", "a");
    let record = record_of(&source, &built_bytes(&source, "one"), &version("4.0.0"));
    let mut json: serde_json::Value = serde_json::from_slice(&record.to_bytes()).unwrap();
    assert!(read_published(&version("4.0.0"), &record.to_bytes()).is_ok());
    json.as_object_mut().unwrap().remove("templateContract");
    assert!(read_published(&version("4.0.0"), json.to_string().as_bytes()).is_err());
}
