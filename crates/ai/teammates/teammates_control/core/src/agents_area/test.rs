use super::*;

/// A removal a runtime update holds is busy, to retry, not a failed service.
#[test]
fn a_computer_held_by_a_runtime_update_is_busy() {
    assert_eq!(
        admin_error(AgentAdminError::Agents(TeamAgentError::ComputerBusy)),
        AdminError::Busy {
            message:
                "a runtime update or recovery is holding the agent's computer; try again shortly"
                    .to_owned(),
        }
    );
    assert_eq!(
        admin_error(AgentAdminError::Agents(TeamAgentError::internal(
            std::io::Error::other("auth service answered 500")
        ))),
        AdminError::Upstream {
            message: "a service the command needs failed".to_owned(),
        }
    );
}
