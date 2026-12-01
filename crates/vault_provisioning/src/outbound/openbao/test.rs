//! The provisioner against a disposable OpenBao 2.7.2, ported from
//! `infra/openbao/test_provisioner_fixture.py`. Ignored unless
//! `PASSWORDS_TEST_OPENBAO_ADDRESS` (loopback http) and `BAO_TOKEN` (its root
//! token, used only to arrange state through `fixture_root.py`) are set; see
//! this crate's AGENTS.md.
use super::*;
use crate::{
    domain::{ports::TeamVaults, service::TeamVaultProvisioner, spec::TeamVaultSpec},
    outbound::clock::SystemClock,
};
use openbao_jwt_signer::LocalJwtSigner;
use std::{path::PathBuf, process::Command, time::Duration};
use tokio::sync::OnceCell;
use uuid::Uuid;

const ISSUER: &str = "fixture-passwords";
const PROVISIONER_ISSUER: &str = "fixture-provisioner";
const BUDGET: Duration = Duration::from_secs(8);
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/outbound/openbao/fixture_root.py"
);

struct Fixture {
    address: String,
    root_token: String,
    keys: tempfile::TempDir,
    provisioner_key: String,
}

static FIXTURE: OnceCell<Fixture> = OnceCell::const_new();

#[expect(
    clippy::disallowed_methods,
    reason = "a disposable fixture needs its explicit process environment, never APP_SECRETS_JSON"
)]
fn environment() -> (String, String) {
    (
        std::env::var("PASSWORDS_TEST_OPENBAO_ADDRESS")
            .expect("explicit disposable OpenBao address"),
        std::env::var("BAO_TOKEN").expect("the disposable OpenBao's root token"),
    )
}

/// Generates a P-256 key pair with openssl: `<name>.pem` (PKCS#8) and `<name>.pub`.
fn generate_key(directory: &std::path::Path, name: &str) {
    let private = directory.join(format!("{name}.pem"));
    let status = Command::new("openssl")
        .args([
            "genpkey",
            "-algorithm",
            "EC",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-out",
        ])
        .arg(&private)
        .status()
        .expect("openssl");
    assert!(status.success(), "generate {name} key");
    let status = Command::new("openssl")
        .args(["pkey", "-pubout", "-in"])
        .arg(&private)
        .arg("-out")
        .arg(directory.join(format!("{name}.pub")))
        .status()
        .expect("openssl");
    assert!(status.success(), "derive {name} public key");
}

impl Fixture {
    fn key(&self, name: &str) -> PathBuf {
        self.keys.path().join(name)
    }

    /// Runs `fixture_root.py` with the root token; returns its standard output.
    fn root(&self, arguments: &[&str]) -> String {
        let output = Command::new("python3")
            .arg(SCRIPT)
            .args(arguments)
            .env("OPENBAO_FIXTURE_ADDRESS", &self.address)
            .env("OPENBAO_FIXTURE_ROOT_TOKEN", &self.root_token)
            .output()
            .expect("python3");
        assert!(output.status.success(), "fixture_root.py {}", arguments[0]);
        String::from_utf8(output.stdout).expect("utf-8")
    }

    fn snapshot(&self, team: TeamId) -> serde_json::Value {
        serde_json::from_str(&self.root(&["snapshot", "--team", &team.0.to_string()]))
            .expect("snapshot json")
    }

    fn plant(&self, team: TeamId, case: &str) {
        let service_public = self.key("service.pub");
        let other_public = self.key("other.pub");
        self.root(&[
            "plant",
            "--team",
            &team.0.to_string(),
            "--case",
            case,
            "--issuer",
            ISSUER,
            "--service-public",
            service_public.to_str().expect("path"),
            "--other-public",
            other_public.to_str().expect("path"),
        ]);
    }

    /// Logs in as the document storage service and stores a value.
    fn use_as_service(&self, team: TeamId) {
        let service_key = self.key("service.pem");
        self.root(&[
            "service",
            "--team",
            &team.0.to_string(),
            "--issuer",
            ISSUER,
            "--service-key",
            service_key.to_str().expect("path"),
        ]);
    }

    fn admin(&self) -> OpenBaoVaultAdmin {
        let signer = LocalJwtSigner::from_pkcs8_pem(&self.provisioner_key).expect("P-256 key");
        OpenBaoVaultAdmin::new(&self.address, PROVISIONER_ISSUER.into(), Arc::new(signer))
            .expect("admin")
    }

    fn provisioner(&self) -> TeamVaultProvisioner<OpenBaoVaultAdmin, SystemClock> {
        TeamVaultProvisioner::new(
            self.admin(),
            SystemClock,
            TeamVaultSpec::embedded().expect("spec"),
        )
    }
}

/// Bootstraps the vault once per test process with fresh keys.
async fn fixture() -> &'static Fixture {
    FIXTURE
        .get_or_init(|| async {
            let (address, root_token) = environment();
            let keys = tempfile::tempdir().expect("key directory");
            for name in ["service", "provisioner", "other"] {
                generate_key(keys.path(), name);
            }
            let provisioner_key = std::fs::read_to_string(keys.path().join("provisioner.pem"))
                .expect("provisioner key");
            let fixture = Fixture {
                address,
                root_token,
                keys,
                provisioner_key,
            };
            let service_public = fixture.key("service.pub");
            let provisioner_public = fixture.key("provisioner.pub");
            fixture.root(&[
                "bootstrap",
                "--issuer",
                ISSUER,
                "--service-public",
                service_public.to_str().expect("path"),
                "--provisioner-public",
                provisioner_public.to_str().expect("path"),
                "--provisioner-issuer",
                PROVISIONER_ISSUER,
            ]);
            fixture
        })
        .await
}

fn team() -> TeamId {
    TeamId(Uuid::now_v7())
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn the_provisioner_logs_in_through_its_jwt_role() {
    let fixture = fixture().await;
    fixture.admin().login().await.expect("login");
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn an_unknown_team_inspects_absent() {
    let fixture = fixture().await;
    assert_eq!(
        fixture.provisioner().inspect(team()).await,
        Ok(Readiness::Absent)
    );
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn concurrent_first_uses_create_exactly_one_namespace() {
    let fixture = fixture().await;
    let provisioner = fixture.provisioner();
    let team = team();

    let results =
        futures::future::join_all((0..8).map(|_| provisioner.provision(team, BUDGET))).await;

    assert!(results.iter().all(Result::is_ok), "{results:?}");
    // OpenBao answers a namespace POST that lands after creation finished with
    // an update, so several callers may report creating it; there is one.
    assert!(
        results
            .iter()
            .flatten()
            .any(|provisioned| provisioned.created.contains(&Piece::Namespace))
    );
    let namespaces: Vec<String> =
        serde_json::from_str(&fixture.root(&["namespaces"])).expect("namespaces");
    let path = format!("team-{}/", team.0);
    assert_eq!(namespaces.iter().filter(|name| **name == path).count(), 1);
    assert_eq!(provisioner.inspect(team).await, Ok(Readiness::Ready));
    fixture.use_as_service(team);
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn a_partial_setup_resumes() {
    let fixture = fixture().await;
    let provisioner = fixture.provisioner();
    let team = team();
    fixture.plant(team, "partial");
    assert_eq!(provisioner.inspect(team).await, Ok(Readiness::Partial));

    let provisioned = provisioner
        .provision(team, BUDGET)
        .await
        .expect("provision");

    assert!(!provisioned.created.contains(&Piece::Namespace));
    assert!(!provisioned.created.contains(&Piece::PasswordsMount));
    assert!(provisioned.created.contains(&Piece::TotpMount));
    assert!(provisioned.created.contains(&Piece::LifecycleRole));
    assert_eq!(provisioner.inspect(team).await, Ok(Readiness::Ready));
    fixture.use_as_service(team);
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn a_same_intent_retry_writes_nothing() {
    let fixture = fixture().await;
    let provisioner = fixture.provisioner();
    let team = team();
    assert!(
        provisioner
            .provision(team, BUDGET)
            .await
            .expect("first")
            .created_any()
    );
    fixture.use_as_service(team);
    // Includes the policy's version and modified time.
    let before = fixture.snapshot(team);

    let retry = provisioner.provision(team, BUDGET).await.expect("retry");

    assert_eq!(retry.created, []);
    assert_eq!(fixture.snapshot(team), before);
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn an_operators_healthy_namespace_is_left_untouched() {
    let fixture = fixture().await;
    let provisioner = fixture.provisioner();
    let team = team();
    fixture.plant(team, "operator");
    fixture.use_as_service(team);
    let before = fixture.snapshot(team);
    assert_eq!(provisioner.inspect(team).await, Ok(Readiness::Ready));

    let provisioned = provisioner
        .provision(team, BUDGET)
        .await
        .expect("provision");

    assert_eq!(provisioned.created, []);
    assert_eq!(fixture.snapshot(team), before);
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn incompatible_config_is_refused_and_left_unchanged() {
    let fixture = fixture().await;
    let provisioner = fixture.provisioner();
    for (case, piece) in [
        ("passwords-mount", Piece::PasswordsMount),
        ("jwt-config", Piece::JwtConfig),
        ("service-policy", Piece::ServicePolicy),
        ("service-role", Piece::ServiceRole),
    ] {
        let team = team();
        if case != "passwords-mount" {
            provisioner
                .provision(team, BUDGET)
                .await
                .expect("provision");
        }
        fixture.plant(team, case);
        let before = fixture.snapshot(team);

        assert_eq!(
            provisioner.provision(team, BUDGET).await,
            Err(ProvisionError::Incompatible(piece)),
            "{case}"
        );
        assert_eq!(fixture.snapshot(team), before, "{case}");
        assert_eq!(
            provisioner.inspect(team).await,
            Ok(Readiness::Incompatible(piece)),
            "{case}"
        );
    }
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn a_passed_deadline_creates_no_namespace() {
    let fixture = fixture().await;
    let provisioner = fixture.provisioner();
    let team = team();

    assert_eq!(
        provisioner.provision(team, Duration::ZERO).await,
        Err(ProvisionError::DeadlinePassed)
    );
    let snapshot = fixture.snapshot(team);
    assert_eq!(snapshot["namespace"], false);
    // The lifecycle role is written first, so a deadline between them leaves
    // a role and no namespace, never the reverse.
    assert!(!snapshot["lifecycle"].is_null());
    assert_eq!(provisioner.inspect(team).await, Ok(Readiness::Absent));

    let provisioned = provisioner
        .provision(team, BUDGET)
        .await
        .expect("provision");
    assert_eq!(provisioned.created[0], Piece::Namespace);
    assert!(!provisioned.created.contains(&Piece::LifecycleRole));
    assert_eq!(provisioner.inspect(team).await, Ok(Readiness::Ready));
}

#[tokio::test]
#[ignore = "requires a disposable OpenBao 2.7.2 and its root token"]
async fn every_created_namespace_has_its_lifecycle_role() {
    let fixture = fixture().await;
    let provisioned = fixture
        .provisioner()
        .provision(team(), BUDGET)
        .await
        .expect("provision");
    assert_eq!(
        provisioned.created[..2],
        [Piece::LifecycleRole, Piece::Namespace]
    );
}
