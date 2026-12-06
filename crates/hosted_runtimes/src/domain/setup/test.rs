use super::*;
use chrono::TimeZone;

fn at(seconds: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(1_800_000_000 + seconds, 0).unwrap()
}

#[test]
fn a_purchase_times_create_and_boot() {
    let mut timeline = SetupTimeline::started(at(0));

    assert_eq!(
        timeline.advance(&Phase::Provisioning { start: true }, false, false, at(4)),
        vec![]
    );
    assert_eq!(
        timeline.advance(&Phase::Booting, false, false, at(30)),
        vec![PhaseTiming {
            phase: SetupPhase::Create,
            started_at: at(4),
            ended_at: at(30),
        }]
    );
    assert_eq!(
        timeline.advance(&Phase::Running, true, false, at(95)),
        vec![PhaseTiming {
            phase: SetupPhase::Boot,
            started_at: at(30),
            ended_at: at(95),
        }]
    );
    assert_eq!(timeline.total(), Some((at(0), at(95))));
}

#[test]
fn macrod_connecting_before_create_completion_closes_create_and_boot_together() {
    let mut timeline = SetupTimeline::started(at(0));
    timeline.advance(&Phase::Provisioning { start: true }, false, false, at(2));

    assert_eq!(
        timeline.advance(&Phase::Provisioning { start: true }, true, false, at(40)),
        vec![
            PhaseTiming {
                phase: SetupPhase::Create,
                started_at: at(2),
                ended_at: at(40),
            },
            PhaseTiming {
                phase: SetupPhase::Boot,
                started_at: at(40),
                ended_at: at(40),
            },
        ]
    );
}

#[test]
fn a_capacity_wait_is_latched_into_the_create_wait() {
    let mut timeline = SetupTimeline::started(at(0));
    timeline.advance(&Phase::Provisioning { start: false }, false, true, at(1));
    timeline.advance(&Phase::Stopped, false, true, at(10));

    assert_eq!(
        timeline.advance(&Phase::Booting, false, false, at(300)),
        vec![PhaseTiming {
            phase: SetupPhase::Create,
            started_at: at(1),
            ended_at: at(300),
        }]
    );
    assert!(timeline.waited_for_capacity);
}

#[test]
fn completed_setup_ignores_later_restarts() {
    let mut timeline = SetupTimeline::started(at(0));
    timeline.advance(&Phase::Running, true, false, at(50));
    assert!(timeline.complete());

    assert_eq!(
        timeline.advance(&Phase::Booting, false, false, at(500)),
        vec![]
    );
    assert_eq!(
        timeline.advance(&Phase::Running, true, false, at(600)),
        vec![]
    );
    assert_eq!(timeline.total(), Some((at(0), at(50))));
}

#[test]
fn timelines_round_trip_and_billed_states_still_decode() {
    let mut timeline = SetupTimeline::started(at(0));
    timeline.advance(&Phase::Booting, false, false, at(9));
    let json = serde_json::to_value(&timeline).unwrap();
    assert_eq!(
        serde_json::from_value::<SetupTimeline>(json).unwrap(),
        timeline
    );

    // A row written while computers were billed: its billing is ignored.
    let untimed = serde_json::json!({
        "phase": { "phase": "running" },
        "power": "on",
        "billing": { "billing": "active", "subscription_item": "si_untimed" },
        "billing_changed_at": "2026-11-04T12:00:00Z",
        "daemon_connected": true,
        "daemon_misses": 0,
        "recent_crashes": [],
        "power_on_requested": false
    });
    let state: crate::domain::lifecycle::ComputerState = serde_json::from_value(untimed).unwrap();
    assert_eq!(state.setup, None);
}

#[test]
fn an_agent_computer_times_its_hand_off_and_the_agents_start() {
    let mut timeline = SetupTimeline::started(at(0));
    timeline.advance(&Phase::Booting, false, false, at(3));
    timeline.advance(&Phase::Running, true, false, at(4));
    let quiet = AgentProgress {
        reported_online: false,
        delivered: false,
    };

    // Connected, but nothing handed over yet.
    assert_eq!(timeline.advance_agent(quiet, at(5)), vec![]);
    assert_eq!(
        timeline.advance_agent(
            AgentProgress {
                reported_online: false,
                delivered: true,
            },
            at(6)
        ),
        vec![PhaseTiming {
            phase: SetupPhase::AgentHandoff,
            started_at: at(4),
            ended_at: at(6),
        }]
    );
    // A redelivery after the start deadline changes nothing.
    assert_eq!(
        timeline.advance_agent(
            AgentProgress {
                reported_online: false,
                delivered: true,
            },
            at(200)
        ),
        vec![]
    );
    assert_eq!(
        timeline.advance_agent(
            AgentProgress {
                reported_online: true,
                delivered: false,
            },
            at(214)
        ),
        vec![PhaseTiming {
            phase: SetupPhase::AgentStart,
            started_at: at(6),
            ended_at: at(214),
        }]
    );
    assert_eq!(timeline.advance_agent(quiet, at(300)), vec![]);
}

#[test]
fn a_computer_without_an_agent_times_no_agent_phases() {
    let mut timeline = SetupTimeline::started(at(0));
    timeline.advance(&Phase::Running, true, false, at(4));

    assert_eq!(
        timeline.advance_agent(
            AgentProgress {
                reported_online: true,
                delivered: false,
            },
            at(5)
        ),
        vec![]
    );
}

/// A start given up on after its retries stops the wait without a report:
/// the agent never came online, so no start is timed.
#[test]
fn giving_up_on_an_agent_times_no_start() {
    let mut timeline = SetupTimeline::started(at(0));
    timeline.advance(&Phase::Running, true, false, at(4));
    timeline.advance_agent(
        AgentProgress {
            reported_online: false,
            delivered: true,
        },
        at(5),
    );

    assert_eq!(
        timeline.advance_agent(
            AgentProgress {
                reported_online: false,
                delivered: false,
            },
            at(400)
        ),
        vec![]
    );
    assert_eq!(timeline.agent_online_at, None);
}
