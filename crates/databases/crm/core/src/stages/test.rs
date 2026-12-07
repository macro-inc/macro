use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use entity_access_core::models::{
    Entity, EntityAccessReceipt, EntityPermission, EntityType, TeamRole,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use system_properties_core::model::StageOption;

use super::*;
use crate::model::CrmPermissionRole;

#[derive(Clone)]
struct StubSettings {
    settings: Arc<Mutex<CrmTeamSettings>>,
    patches: Arc<Mutex<Vec<CrmTeamSettingsPatch>>>,
    crm_access: bool,
}

impl StubSettings {
    fn requiring(role: CrmPermissionRole) -> Self {
        let stub = Self {
            settings: Arc::default(),
            patches: Arc::default(),
            crm_access: true,
        };
        stub.settings.lock().unwrap().edit_stages_role = role;
        stub
    }

    fn customized(self, labels: &[&str]) -> Self {
        self.settings.lock().unwrap().default_stages = Some(
            labels
                .iter()
                .map(|label| TeamStage {
                    id: Uuid::now_v7(),
                    label: (*label).to_string(),
                })
                .collect(),
        );
        self
    }

    fn with_closed(self, ids: Vec<Uuid>) -> Self {
        self.settings.lock().unwrap().closed_stage_ids = Some(ids);
        self
    }

    fn stage_ids(&self) -> Vec<Uuid> {
        self.stored()
            .unwrap_or_default()
            .iter()
            .map(|stage| stage.id)
            .collect()
    }

    fn stored(&self) -> Option<Vec<TeamStage>> {
        self.settings.lock().unwrap().default_stages.clone()
    }

    fn patches(&self) -> Vec<CrmTeamSettingsPatch> {
        self.patches.lock().unwrap().clone()
    }
}

impl TeamSettingsStore for StubSettings {
    async fn read_team_settings(&self, _team_id: &Uuid) -> Result<CrmTeamSettings, CrmError> {
        Ok(self.settings.lock().unwrap().clone())
    }

    async fn patch_team_settings(
        &self,
        _team_id: &Uuid,
        patch: &CrmTeamSettingsPatch,
    ) -> Result<CrmTeamSettings, CrmError> {
        self.patches.lock().unwrap().push(patch.clone());
        let mut settings = self.settings.lock().unwrap();
        if let Some(closed) = &patch.closed_stage_ids {
            settings.closed_stage_ids = closed.clone();
        }
        if let Some(legacy) = &patch.legacy_stage_ids {
            settings.legacy_stage_ids = legacy.clone();
        }
        if let Some(stages) = &patch.default_stages {
            settings.default_stages = stages.clone();
        }
        Ok(settings.clone())
    }
}

impl crate::auth::CrmMemberAccess for StubSettings {
    async fn member_has_crm_access(&self, _: uuid::Uuid, _: &str) -> Result<bool, CrmError> {
        Ok(self.crm_access)
    }
}

fn receipt_with_role(role: TeamRole) -> CrmTeamReceipt<MemberTeamRole> {
    let user = MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned();
    CrmTeamReceipt::from_team_receipt(
        EntityAccessReceipt::<MemberTeamRole>::try_new_authenticated_user(
            user,
            Entity {
                entity_id: Uuid::now_v7().to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role },
        )
        .unwrap(),
    )
    .unwrap()
}

fn admin() -> CrmTeamReceipt<MemberTeamRole> {
    receipt_with_role(TeamRole::Admin)
}

fn new_stage(label: &str) -> StageInput {
    StageInput {
        id: None,
        label: label.to_string(),
    }
}

fn keep(id: Uuid, label: &str) -> StageInput {
    StageInput {
        id: Some(id),
        label: label.to_string(),
    }
}

fn labels(stages: &[TeamStage]) -> Vec<&str> {
    stages.iter().map(|stage| stage.label.as_str()).collect()
}

#[tokio::test]
async fn member_cannot_edit_stages_when_admin_required() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin);
    let err = CrmStageServiceImpl::new(settings.clone())
        .replace_stages(
            &receipt_with_role(TeamRole::Member),
            vec![new_stage("Lead")],
        )
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        CrmError::StageEditRoleRequired(CrmPermissionRole::Admin)
    ));
    assert!(settings.patches().is_empty());
}

#[tokio::test]
async fn admin_cannot_edit_stages_when_owner_required() {
    let settings = StubSettings::requiring(CrmPermissionRole::Owner);
    let err = CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![new_stage("Lead")])
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        CrmError::StageEditRoleRequired(CrmPermissionRole::Owner)
    ));
    assert!(settings.patches().is_empty());
}

#[tokio::test]
async fn owner_satisfies_every_threshold() {
    for required in [CrmPermissionRole::Admin, CrmPermissionRole::Owner] {
        CrmStageServiceImpl::new(StubSettings::requiring(required))
            .replace_stages(&receipt_with_role(TeamRole::Owner), vec![new_stage("Lead")])
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn reset_is_gated_the_same_way() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead"]);
    let err = CrmStageServiceImpl::new(settings.clone())
        .reset_stages(&receipt_with_role(TeamRole::Member))
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::StageEditRoleRequired(_)));
    assert!(settings.patches().is_empty());
}

#[tokio::test]
async fn any_member_with_crm_access_reads_the_stages() {
    let settings = StubSettings::requiring(CrmPermissionRole::Owner);
    let service = CrmStageServiceImpl::new(settings.clone());
    let member = receipt_with_role(TeamRole::Member);
    let defaults = service.default_stages(&member).await.unwrap();
    assert!(!defaults.customized);
    assert_eq!(
        labels(&defaults.stages),
        [
            "Lead",
            "Qualified",
            "Demo",
            "Trial",
            "Negotiation",
            "Customer",
            "Churned"
        ]
    );
    assert_eq!(defaults.stages[0].id, StageOption::Lead.uuid());

    let settings = settings.customized(&["Discovery"]);
    let custom = service.default_stages(&member).await.unwrap();
    assert!(custom.customized);
    assert_eq!(Some(custom.stages), settings.stored());

    let denied = StubSettings {
        crm_access: false,
        ..settings
    };
    assert!(matches!(
        CrmStageServiceImpl::new(denied)
            .default_stages(&member)
            .await
            .unwrap_err(),
        CrmError::AccessDenied
    ));
}

#[tokio::test]
async fn customizing_stores_the_list_in_order_with_new_ids() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin);
    let set = CrmStageServiceImpl::new(settings.clone())
        .replace_stages(
            &admin(),
            vec![
                new_stage(" Lead "),
                new_stage("Demo"),
                new_stage("Customer"),
            ],
        )
        .await
        .unwrap();
    assert!(set.customized);
    assert_eq!(labels(&set.stages), ["Lead", "Demo", "Customer"]);
    assert!(
        set.stages
            .iter()
            .all(|stage| stage.id.get_version_num() == 7)
    );
    assert_eq!(settings.stored(), Some(set.stages));
    assert_eq!(settings.patches().len(), 1);
}

#[tokio::test]
async fn uncustomized_team_rejects_stage_ids() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin);
    let err = CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![keep(StageOption::Lead.uuid(), "Lead")])
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::InvalidRequest(_)));
    assert!(settings.patches().is_empty());
}

#[tokio::test]
async fn a_replace_keeps_named_ids_and_drops_the_rest() {
    let settings =
        StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead", "Demo", "Won"]);
    let [lead, demo, _won] = settings.stage_ids()[..] else {
        panic!("expected three stages");
    };
    let set = CrmStageServiceImpl::new(settings.clone())
        .replace_stages(
            &admin(),
            vec![
                keep(demo, "Product demo"),
                new_stage("Signed"),
                keep(lead, "Lead"),
            ],
        )
        .await
        .unwrap();
    assert_eq!(labels(&set.stages), ["Product demo", "Signed", "Lead"]);
    assert_eq!(set.stages[0].id, demo);
    assert_eq!(set.stages[2].id, lead);
    assert!(![lead, demo].contains(&set.stages[1].id));
    assert_eq!(settings.stored(), Some(set.stages));
}

#[tokio::test]
async fn unchanged_stages_are_not_rewritten() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead", "Won"]);
    let [lead, won] = settings.stage_ids()[..] else {
        panic!("expected two stages");
    };
    CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![keep(lead, "Lead"), keep(won, "Won")])
        .await
        .unwrap();
    assert!(settings.patches().is_empty());
}

#[tokio::test]
async fn deleting_a_closed_stage_prunes_the_closed_set() {
    let settings =
        StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead", "Won", "Lost"]);
    let [lead, won, lost] = settings.stage_ids()[..] else {
        panic!("expected three stages");
    };
    let settings = settings.with_closed(vec![won, lost]);
    CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![keep(lead, "Lead"), keep(won, "Won")])
        .await
        .unwrap();
    let patches = settings.patches();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].closed_stage_ids, Some(Some(vec![won])));
}

#[tokio::test]
async fn an_identical_put_still_prunes_stale_closed_ids() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead", "Won"]);
    let [lead, won] = settings.stage_ids()[..] else {
        panic!("expected two stages");
    };
    let settings = settings.with_closed(vec![won, Uuid::now_v7()]);
    CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![keep(lead, "Lead"), keep(won, "Won")])
        .await
        .unwrap();
    let patches = settings.patches();
    assert_eq!(patches[0].default_stages, None);
    assert_eq!(patches[0].closed_stage_ids, Some(Some(vec![won])));
}

#[tokio::test]
async fn deleting_the_last_closed_stage_keeps_an_explicit_empty_set() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead", "Won"]);
    let [lead, won] = settings.stage_ids()[..] else {
        panic!("expected two stages");
    };
    let settings = settings.with_closed(vec![won]);
    CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![keep(lead, "Lead")])
        .await
        .unwrap();
    assert_eq!(settings.patches()[0].closed_stage_ids, Some(Some(vec![])));
}

#[tokio::test]
async fn customizing_clears_closed_ids_that_pointed_at_the_defaults() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin)
        .with_closed(vec![StageOption::Customer.uuid()]);
    CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![new_stage("Lead")])
        .await
        .unwrap();
    assert_eq!(settings.patches()[0].closed_stage_ids, Some(None));
}

#[tokio::test]
async fn deleting_an_unclosed_stage_leaves_the_closed_set_alone() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead", "Won"]);
    let [lead, won] = settings.stage_ids()[..] else {
        panic!("expected two stages");
    };
    let settings = settings.with_closed(vec![won]);
    CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![keep(won, "Won")])
        .await
        .unwrap();
    let patches = settings.patches();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].closed_stage_ids, None);
    assert!(!settings.stage_ids().contains(&lead));
}

#[tokio::test]
async fn foreign_stage_id_is_rejected_before_any_write() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead"]);
    let err = CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![keep(Uuid::now_v7(), "Lead")])
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::InvalidRequest(_)));
    assert!(settings.patches().is_empty());
}

#[tokio::test]
async fn invalid_sets_are_rejected() {
    let too_many = (0..=MAX_STAGES)
        .map(|index| new_stage(&format!("Stage {index}")))
        .collect();
    for stages in [
        vec![],
        vec![new_stage("  ")],
        vec![new_stage(&"x".repeat(MAX_STAGE_LABEL_CHARS + 1))],
        vec![new_stage("Lead"), new_stage("lead")],
        too_many,
    ] {
        let settings = StubSettings::requiring(CrmPermissionRole::Admin);
        let err = CrmStageServiceImpl::new(settings.clone())
            .replace_stages(&admin(), stages)
            .await
            .unwrap_err();
        assert!(matches!(err, CrmError::InvalidRequest(_)));
        assert!(settings.patches().is_empty());
    }
}

#[tokio::test]
async fn a_stage_id_named_twice_is_rejected_before_any_write() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead"]);
    let [lead] = settings.stage_ids()[..] else {
        panic!("expected one stage");
    };
    let err = CrmStageServiceImpl::new(settings.clone())
        .replace_stages(&admin(), vec![keep(lead, "Lead"), keep(lead, "Demo")])
        .await
        .unwrap_err();
    assert!(matches!(err, CrmError::InvalidRequest(_)));
    assert!(settings.patches().is_empty());
}

#[tokio::test]
async fn reset_goes_back_to_macros_stages_and_clears_the_closed_set() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin).customized(&["Lead", "Won"]);
    let won = settings.stage_ids()[1];
    let settings = settings.with_closed(vec![won]);
    let service = CrmStageServiceImpl::new(settings.clone());
    service.reset_stages(&admin()).await.unwrap();
    let patches = settings.patches();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].default_stages, Some(None));
    assert_eq!(patches[0].closed_stage_ids, Some(None));
    assert!(!service.default_stages(&admin()).await.unwrap().customized);
}

#[tokio::test]
async fn reset_on_defaults_writes_nothing_unless_a_closed_set_is_stale() {
    let settings = StubSettings::requiring(CrmPermissionRole::Admin);
    CrmStageServiceImpl::new(settings.clone())
        .reset_stages(&admin())
        .await
        .unwrap();
    assert!(settings.patches().is_empty());

    let settings = StubSettings::requiring(CrmPermissionRole::Admin)
        .with_closed(vec![StageOption::Customer.uuid()]);
    CrmStageServiceImpl::new(settings.clone())
        .reset_stages(&admin())
        .await
        .unwrap();
    assert_eq!(settings.patches()[0].default_stages, None);
    assert_eq!(settings.patches()[0].closed_stage_ids, Some(None));
}

/// Companies still read their own Stage through `legacy_stage_ids` until
/// that field leaves Company, so the default stages never write it.
#[tokio::test]
async fn edits_and_resets_leave_legacy_stage_ids_alone() {
    let legacy = BTreeMap::from([(StageOption::Lead.uuid(), Uuid::now_v7())]);
    let settings = StubSettings::requiring(CrmPermissionRole::Admin);
    settings.settings.lock().unwrap().legacy_stage_ids = legacy.clone();
    let service = CrmStageServiceImpl::new(settings.clone());
    service
        .replace_stages(&admin(), vec![new_stage("Lead"), new_stage("Won")])
        .await
        .unwrap();
    service.reset_stages(&admin()).await.unwrap();
    assert!(
        settings
            .patches()
            .iter()
            .all(|patch| patch.legacy_stage_ids.is_none())
    );
    assert_eq!(settings.settings.lock().unwrap().legacy_stage_ids, legacy);
}
