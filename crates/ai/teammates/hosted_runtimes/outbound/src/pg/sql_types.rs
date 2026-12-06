//! The Postgres enum types behind the core's state enums. Each mirrors its
//! domain enum variant for variant, so the core stays free of `sqlx`; the
//! queries name these types by the same names the domain uses.

use hosted_runtimes_core::image_admin::ImageFamily as DomainImageFamily;
use hosted_runtimes_core::image_upgrade::ComputerUpgradeState as DomainComputerUpgradeState;
use hosted_runtimes_core::image_upgrade::UpgradeState as DomainUpgradeState;
use hosted_runtimes_core::lifecycle::TimerKind as DomainTimerKind;
use hosted_runtimes_core::moves::MoveStage as DomainMoveStage;

/// The `computer_timer_kind` Postgres enum, as [`DomainTimerKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "computer_timer_kind", rename_all = "snake_case")]
pub(crate) enum TimerKind {
    DaemonMissing,
    RestartDue,
    PowerOnRetry,
    CapacityChanged,
    AgentStartDue,
    AgentRedeliver,
}

impl From<TimerKind> for DomainTimerKind {
    fn from(value: TimerKind) -> Self {
        match value {
            TimerKind::DaemonMissing => Self::DaemonMissing,
            TimerKind::RestartDue => Self::RestartDue,
            TimerKind::PowerOnRetry => Self::PowerOnRetry,
            TimerKind::CapacityChanged => Self::CapacityChanged,
            TimerKind::AgentStartDue => Self::AgentStartDue,
            TimerKind::AgentRedeliver => Self::AgentRedeliver,
        }
    }
}

impl From<DomainTimerKind> for TimerKind {
    fn from(value: DomainTimerKind) -> Self {
        match value {
            DomainTimerKind::DaemonMissing => Self::DaemonMissing,
            DomainTimerKind::RestartDue => Self::RestartDue,
            DomainTimerKind::PowerOnRetry => Self::PowerOnRetry,
            DomainTimerKind::CapacityChanged => Self::CapacityChanged,
            DomainTimerKind::AgentStartDue => Self::AgentStartDue,
            DomainTimerKind::AgentRedeliver => Self::AgentRedeliver,
        }
    }
}

/// The `computer_move_stage` Postgres enum, as [`DomainMoveStage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "computer_move_stage", rename_all = "snake_case")]
pub(crate) enum MoveStage {
    Seeding,
    CuttingOver,
    Verifying,
    RollingBack,
    Committed,
    RolledBack,
    Failed,
}

impl From<MoveStage> for DomainMoveStage {
    fn from(value: MoveStage) -> Self {
        match value {
            MoveStage::Seeding => Self::Seeding,
            MoveStage::CuttingOver => Self::CuttingOver,
            MoveStage::Verifying => Self::Verifying,
            MoveStage::RollingBack => Self::RollingBack,
            MoveStage::Committed => Self::Committed,
            MoveStage::RolledBack => Self::RolledBack,
            MoveStage::Failed => Self::Failed,
        }
    }
}

impl From<DomainMoveStage> for MoveStage {
    fn from(value: DomainMoveStage) -> Self {
        match value {
            DomainMoveStage::Seeding => Self::Seeding,
            DomainMoveStage::CuttingOver => Self::CuttingOver,
            DomainMoveStage::Verifying => Self::Verifying,
            DomainMoveStage::RollingBack => Self::RollingBack,
            DomainMoveStage::Committed => Self::Committed,
            DomainMoveStage::RolledBack => Self::RolledBack,
            DomainMoveStage::Failed => Self::Failed,
        }
    }
}

/// The `image_upgrade_state` Postgres enum, as [`DomainUpgradeState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "image_upgrade_state", rename_all = "snake_case")]
pub(crate) enum UpgradeState {
    Staging,
    Rolling,
    Paused,
    Done,
    Failed,
}

impl From<UpgradeState> for DomainUpgradeState {
    fn from(value: UpgradeState) -> Self {
        match value {
            UpgradeState::Staging => Self::Staging,
            UpgradeState::Rolling => Self::Rolling,
            UpgradeState::Paused => Self::Paused,
            UpgradeState::Done => Self::Done,
            UpgradeState::Failed => Self::Failed,
        }
    }
}

impl From<DomainUpgradeState> for UpgradeState {
    fn from(value: DomainUpgradeState) -> Self {
        match value {
            DomainUpgradeState::Staging => Self::Staging,
            DomainUpgradeState::Rolling => Self::Rolling,
            DomainUpgradeState::Paused => Self::Paused,
            DomainUpgradeState::Done => Self::Done,
            DomainUpgradeState::Failed => Self::Failed,
        }
    }
}

/// The `image_upgrade_computer_state` Postgres enum, as [`DomainComputerUpgradeState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "image_upgrade_computer_state", rename_all = "snake_case")]
pub(crate) enum ComputerUpgradeState {
    Waiting,
    Replacing,
    Verifying,
    RollingBack,
    Upgraded,
    Skipped,
    RolledBack,
    RollbackFailed,
    Failed,
}

impl From<ComputerUpgradeState> for DomainComputerUpgradeState {
    fn from(value: ComputerUpgradeState) -> Self {
        match value {
            ComputerUpgradeState::Waiting => Self::Waiting,
            ComputerUpgradeState::Replacing => Self::Replacing,
            ComputerUpgradeState::Verifying => Self::Verifying,
            ComputerUpgradeState::RollingBack => Self::RollingBack,
            ComputerUpgradeState::Upgraded => Self::Upgraded,
            ComputerUpgradeState::Skipped => Self::Skipped,
            ComputerUpgradeState::RolledBack => Self::RolledBack,
            ComputerUpgradeState::RollbackFailed => Self::RollbackFailed,
            ComputerUpgradeState::Failed => Self::Failed,
        }
    }
}

impl From<DomainComputerUpgradeState> for ComputerUpgradeState {
    fn from(value: DomainComputerUpgradeState) -> Self {
        match value {
            DomainComputerUpgradeState::Waiting => Self::Waiting,
            DomainComputerUpgradeState::Replacing => Self::Replacing,
            DomainComputerUpgradeState::Verifying => Self::Verifying,
            DomainComputerUpgradeState::RollingBack => Self::RollingBack,
            DomainComputerUpgradeState::Upgraded => Self::Upgraded,
            DomainComputerUpgradeState::Skipped => Self::Skipped,
            DomainComputerUpgradeState::RolledBack => Self::RolledBack,
            DomainComputerUpgradeState::RollbackFailed => Self::RollbackFailed,
            DomainComputerUpgradeState::Failed => Self::Failed,
        }
    }
}

/// The `image_family` Postgres enum, as [`DomainImageFamily`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "image_family", rename_all = "snake_case")]
pub(crate) enum ImageFamily {
    Regular,
    Agent,
}

impl From<ImageFamily> for DomainImageFamily {
    fn from(value: ImageFamily) -> Self {
        match value {
            ImageFamily::Regular => Self::Regular,
            ImageFamily::Agent => Self::Agent,
        }
    }
}

impl From<DomainImageFamily> for ImageFamily {
    fn from(value: DomainImageFamily) -> Self {
        match value {
            DomainImageFamily::Regular => Self::Regular,
            DomainImageFamily::Agent => Self::Agent,
        }
    }
}
