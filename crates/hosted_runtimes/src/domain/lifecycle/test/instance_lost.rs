use super::*;

fn state(phase: Phase, power: Power) -> ComputerState {
    ComputerState {
        provision_traceparent: None,
        setup: None,
        phase,
        power,
        macrod_connected: true,
        macrod_misses: 0,
        recent_crashes: vec![],
        power_on_requested: true,
        capacity_wait: None,
        retried_by_team: false,
        failure: None,
        awaiting_agent: false,
        first_start_failures: 0,
        agent_handed_over: false,
    }
}

#[test]
fn loss_recreates_every_phase_according_to_power_and_capacity() {
    for phase in [
        Phase::Running,
        Phase::Booting,
        Phase::Crashed {
            restarts: 1,
            retry: Some(Retry {
                attempt: 0,
                next_at: now(),
            }),
        },
        Phase::Crashed {
            restarts: 3,
            retry: None,
        },
        Phase::Stopped,
        Phase::Stopping,
        Phase::Provisioning { start: true },
        Phase::Provisioning { start: false },
    ] {
        for power in [Power::On, Power::Off] {
            for host_has_room in [true, false] {
                {
                    let (next, effects) = transition(
                        &state(phase.clone(), power),
                        &Event::InstanceLost,
                        context(host_has_room),
                    )
                    .unwrap();
                    let start = power == Power::On && host_has_room;
                    assert_eq!(next.phase, Phase::Provisioning { start });
                    assert_eq!(
                        next.power_on_requested,
                        power == Power::On && !host_has_room
                    );
                    assert!(!next.macrod_connected);
                    assert_eq!(
                        effects,
                        vec![Effect::Create {
                            host: HOST,
                            start,
                            generation: crate::domain::enrollment::EnrollmentGeneration::new(1)
                        }]
                    );
                }
            }
        }
    }
}

#[test]
fn loss_is_ignored_after_release() {
    let released = state(Phase::Destroying, Power::Off);
    let (next, effects) = transition(&released, &Event::InstanceLost, context(true)).unwrap();
    assert_eq!(next, released);
    assert!(effects.is_empty());
}
