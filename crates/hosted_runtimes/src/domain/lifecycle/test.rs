mod redeploy;

use chrono::{DateTime, TimeZone, Utc};
use proptest::prelude::*;

use super::*;

mod first_start;
mod instance_lost;
mod recovery;
mod setup_notice;

const HOST: HostId = HostId::new(uuid::Uuid::from_u128(
    0x0000_0000_0000_4000_8000_0000_0000_0001,
));

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 4, 12, 0, 0).unwrap()
}

/// A powered-on computer in `phase`, for tests to adjust.
fn running_on(phase: Phase) -> ComputerState {
    ComputerState {
        provision_traceparent: None,
        setup: None,
        phase,
        power: Power::On,
        macrod_connected: false,
        macrod_misses: 0,
        recent_crashes: vec![],
        power_on_requested: false,
        capacity_wait: None,
        retried_by_team: false,
        failure: None,
        awaiting_agent: false,
        first_start_failures: 0,
        agent_handed_over: false,
    }
}

fn context(host_has_room: bool) -> Context {
    Context {
        host: HOST,
        enrollment_generation: crate::domain::enrollment::EnrollmentGeneration::new(0),
        now: now(),
        host_has_room,
    }
}

#[test]
fn stopped_computer_starts_on_power_on() {
    let state = ComputerState {
        phase: Phase::Stopped,
        power: Power::Off,
        macrod_connected: false,
        provision_traceparent: None,
        setup: None,
        macrod_misses: 0,
        recent_crashes: vec![],
        power_on_requested: false,
        capacity_wait: None,
        retried_by_team: false,
        failure: None,
        awaiting_agent: false,
        first_start_failures: 0,
        agent_handed_over: false,
    };

    let (next, effects) = transition(&state, &Event::PowerOn, context(true)).unwrap();

    assert_eq!(
        next,
        ComputerState {
            provision_traceparent: None,
            setup: None,
            phase: Phase::Booting,
            power: Power::On,
            macrod_connected: false,
            macrod_misses: 0,
            recent_crashes: vec![],
            power_on_requested: false,
            capacity_wait: None,
            retried_by_team: false,
            failure: None,
            awaiting_agent: false,
            first_start_failures: 0,
            agent_handed_over: false,
        }
    );
    assert_eq!(
        effects,
        vec![
            Effect::Start { host: HOST },
            Effect::ScheduleTimer {
                kind: TimerKind::MacrodMissing,
                at: now() + MACROD_GRACE,
            },
        ]
    );
}

#[test]
fn a_confirmed_purchase_provisions_with_room() {
    let (state, effects) = provision(
        crate::domain::setup::SetupTimeline::started(now() - Duration::seconds(5)),
        None,
        false,
        context(true),
    );

    assert_eq!(state.phase, Phase::Provisioning { start: true });
    assert_eq!(state.power, Power::On);
    assert!(!state.power_on_requested);
    assert_eq!(
        effects,
        vec![Effect::Create {
            host: HOST,
            start: true,
            generation: crate::domain::enrollment::EnrollmentGeneration::new(1),
        }]
    );
}

#[test]
fn a_confirmed_purchase_on_a_full_host_creates_stopped_and_waits() {
    let (state, effects) = provision(
        crate::domain::setup::SetupTimeline::started(now()),
        None,
        false,
        context(false),
    );

    assert_eq!(state.phase, Phase::Provisioning { start: false });
    assert!(state.power_on_requested);
    assert_eq!(
        effects,
        vec![Effect::Create {
            host: HOST,
            start: false,
            generation: crate::domain::enrollment::EnrollmentGeneration::new(1),
        }]
    );
}

#[test]
fn backoff_doubles_from_its_first_delay_to_its_cap() {
    let delays: Vec<i64> = (0..8)
        .map(|attempt| backoff(CAPACITY_BACKOFF, attempt).num_seconds())
        .collect();
    assert_eq!(delays, vec![20, 40, 80, 160, 320, 600, 600, 600]);
    let restarts: Vec<i64> = (0..3)
        .map(|attempt| backoff(RESTART_BACKOFF, attempt).num_seconds())
        .collect();
    assert_eq!(restarts, vec![30, 60, 120]);
    assert_eq!(backoff(AGENT_UNDO_BACKOFF, u8::MAX).num_seconds(), 3600);
}

struct Case {
    name: &'static str,
    phase: Phase,
    power: Power,
    macrod_connected: bool,
    recent_crashes: Vec<DateTime<Utc>>,
    power_on_requested: bool,
    event: Event,
    host_has_room: bool,
    expected: Result<Expected, Rejected>,
}

struct Expected {
    phase: Phase,
    power: Power,
    power_on_requested: bool,
    effects: Vec<Effect>,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "release now destroys the guest and its disks",
            phase: Phase::Running,
            power: Power::On,
            macrod_connected: true,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::ReleaseNow,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Destroying,
                power: Power::On,
                power_on_requested: false,
                effects: vec![Effect::Destroy { host: HOST }, Effect::RevokeHarness],
            }),
        },
        Case {
            name: "started instance boots",
            phase: Phase::Provisioning { start: true },
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::InstanceStarted,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Booting,
                power: Power::On,
                power_on_requested: false,
                effects: vec![Effect::ScheduleTimer {
                    kind: TimerKind::MacrodMissing,
                    at: now() + MACROD_GRACE,
                }],
            }),
        },
        Case {
            name: "instance created stopped retries its power-on",
            phase: Phase::Provisioning { start: false },
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: true,
            event: Event::InstanceStopped,
            host_has_room: false,
            expected: Ok(Expected {
                phase: Phase::Stopped,
                power: Power::On,
                power_on_requested: true,
                effects: vec![Effect::ScheduleTimer {
                    kind: TimerKind::PowerOnRetry,
                    at: now() + Duration::seconds(20),
                }],
            }),
        },
        Case {
            name: "macrod connecting makes it running",
            phase: Phase::Booting,
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::MacrodConnected,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Running,
                power: Power::On,
                power_on_requested: false,
                effects: vec![],
            }),
        },
        Case {
            name: "macrod gone while running restarts after backoff",
            phase: Phase::Running,
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::MacrodMissing {
                instance_status: None,
            },
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Crashed {
                    restarts: 1,
                    retry: Some(Retry {
                        attempt: 0,
                        next_at: now() + Duration::seconds(30),
                    }),
                },
                power: Power::On,
                power_on_requested: false,
                effects: vec![Effect::ScheduleTimer {
                    kind: TimerKind::RestartDue,
                    at: now() + Duration::seconds(30),
                }],
            }),
        },
        Case {
            name: "backoff doubles with each recent crash",
            phase: Phase::Running,
            power: Power::On,
            macrod_connected: true,
            recent_crashes: vec![now() - Duration::minutes(2)],
            power_on_requested: false,
            event: Event::VmCrashed,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Crashed {
                    restarts: 2,
                    retry: Some(Retry {
                        attempt: 1,
                        next_at: now() + Duration::seconds(60),
                    }),
                },
                power: Power::On,
                power_on_requested: false,
                effects: vec![Effect::ScheduleTimer {
                    kind: TimerKind::RestartDue,
                    at: now() + Duration::seconds(60),
                }],
            }),
        },
        Case {
            name: "third crash in the window gives up and pages",
            phase: Phase::Running,
            power: Power::On,
            macrod_connected: true,
            recent_crashes: vec![now() - Duration::minutes(10), now() - Duration::minutes(1)],
            power_on_requested: false,
            event: Event::VmCrashed,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Crashed {
                    restarts: 3,
                    retry: None,
                },
                power: Power::On,
                power_on_requested: false,
                effects: vec![Effect::PageOperator {
                    reason: "3 crashes in 15 minutes".to_owned(),
                }],
            }),
        },
        Case {
            name: "restart timer restarts once due",
            phase: Phase::Crashed {
                restarts: 1,
                retry: Some(Retry {
                    attempt: 0,
                    next_at: now(),
                }),
            },
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![now() - Duration::minutes(1)],
            power_on_requested: false,
            event: Event::RestartDue,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Booting,
                power: Power::On,
                power_on_requested: false,
                effects: vec![
                    Effect::Restart { host: HOST },
                    Effect::ScheduleTimer {
                        kind: TimerKind::MacrodMissing,
                        at: now() + MACROD_GRACE,
                    },
                ],
            }),
        },
        Case {
            name: "a stale restart timer before the backoff changes nothing",
            phase: Phase::Crashed {
                restarts: 2,
                retry: Some(Retry {
                    attempt: 1,
                    next_at: now() + Duration::seconds(30),
                }),
            },
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![now() - Duration::minutes(1), now()],
            power_on_requested: false,
            event: Event::RestartDue,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Crashed {
                    restarts: 2,
                    retry: Some(Retry {
                        attempt: 1,
                        next_at: now() + Duration::seconds(30),
                    }),
                },
                power: Power::On,
                power_on_requested: false,
                effects: vec![],
            }),
        },
        Case {
            name: "power off stops a running computer",
            phase: Phase::Running,
            power: Power::On,
            macrod_connected: true,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::PowerOff,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Stopping,
                power: Power::Off,
                power_on_requested: false,
                effects: vec![Effect::Stop { host: HOST }],
            }),
        },
        Case {
            name: "stop finishes",
            phase: Phase::Stopping,
            power: Power::Off,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::InstanceStopped,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Stopped,
                power: Power::Off,
                power_on_requested: false,
                effects: vec![],
            }),
        },
        Case {
            name: "power on while stopping starts once stopped",
            phase: Phase::Stopping,
            power: Power::Off,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::PowerOn,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Stopping,
                power: Power::On,
                power_on_requested: true,
                effects: vec![],
            }),
        },
        Case {
            name: "operator retry boots a computer that gave up",
            phase: Phase::Crashed {
                restarts: 3,
                retry: None,
            },
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![now() - Duration::minutes(3)],
            power_on_requested: false,
            event: Event::OperatorRetry,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Booting,
                power: Power::On,
                power_on_requested: false,
                effects: vec![
                    Effect::Restart { host: HOST },
                    Effect::ScheduleTimer {
                        kind: TimerKind::MacrodMissing,
                        at: now() + MACROD_GRACE,
                    },
                ],
            }),
        },
        Case {
            name: "operator retry on a running computer is rejected",
            phase: Phase::Running,
            power: Power::On,
            macrod_connected: true,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::OperatorRetry,
            host_has_room: true,
            expected: Err(Rejected::NotFailed),
        },
        Case {
            name: "operator retry with the host full waits for room",
            phase: Phase::Crashed {
                restarts: 3,
                retry: None,
            },
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![now() - Duration::minutes(3)],
            power_on_requested: false,
            event: Event::OperatorRetry,
            host_has_room: false,
            expected: Ok(Expected {
                phase: Phase::Stopped,
                power: Power::On,
                power_on_requested: true,
                effects: vec![Effect::ScheduleTimer {
                    kind: TimerKind::PowerOnRetry,
                    at: now() + Duration::seconds(20),
                }],
            }),
        },
        Case {
            name: "lost host gives up and pages",
            phase: Phase::Running,
            power: Power::On,
            macrod_connected: true,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::HostLost,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Crashed {
                    restarts: 0,
                    retry: None,
                },
                power: Power::On,
                power_on_requested: false,
                effects: vec![Effect::PageOperator {
                    reason: "host lost".to_owned(),
                }],
            }),
        },
        Case {
            name: "effect failure gives up and pages",
            phase: Phase::Booting,
            power: Power::On,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::EffectFailed {
                failure: Failure::Create,
                reason: "create failed".to_owned(),
            },
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Crashed {
                    restarts: 0,
                    retry: None,
                },
                power: Power::On,
                power_on_requested: false,
                effects: vec![Effect::PageOperator {
                    reason: "create failed".to_owned(),
                }],
            }),
        },
        Case {
            name: "a released computer rejects requests",
            phase: Phase::Destroying,
            power: Power::Off,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::PowerOn,
            host_has_room: true,
            expected: Err(Rejected::Released),
        },
        Case {
            name: "a released computer ignores observations",
            phase: Phase::Destroying,
            power: Power::Off,
            macrod_connected: false,
            recent_crashes: vec![],
            power_on_requested: false,
            event: Event::VmCrashed,
            host_has_room: true,
            expected: Ok(Expected {
                phase: Phase::Destroying,
                power: Power::Off,
                power_on_requested: false,
                effects: vec![],
            }),
        },
    ]
}

#[test]
fn transitions() {
    check(cases());
}

fn check(cases: Vec<Case>) {
    for case in cases {
        let state = ComputerState {
            provision_traceparent: None,
            setup: None,
            phase: case.phase,
            power: case.power,
            macrod_connected: case.macrod_connected,
            macrod_misses: 0,
            recent_crashes: case.recent_crashes,
            power_on_requested: case.power_on_requested,
            capacity_wait: None,
            retried_by_team: false,
            failure: None,
            awaiting_agent: false,
            first_start_failures: 0,
            agent_handed_over: false,
        };

        let outcome = transition(&state, &case.event, context(case.host_has_room));

        match (outcome, case.expected) {
            (Ok((next, effects)), Ok(expected)) => {
                assert_eq!(next.phase, expected.phase, "{}: phase", case.name);
                assert_eq!(next.power, expected.power, "{}: power", case.name);
                assert_eq!(
                    next.power_on_requested, expected.power_on_requested,
                    "{}: power_on_requested",
                    case.name
                );
                assert_eq!(effects, expected.effects, "{}: effects", case.name);
            }
            (Err(rejected), Err(expected)) => assert_eq!(rejected, expected, "{}", case.name),
            (Ok(_), Err(expected)) => panic!("{}: expected {expected:?}", case.name),
            (Err(rejected), Ok(_)) => panic!("{}: rejected with {rejected:?}", case.name),
        }
    }
}

fn any_event() -> impl Strategy<Value = Event> {
    prop_oneof![
        Just(Event::InstanceStarted),
        Just(Event::InstanceStopped),
        Just(Event::MacrodConnected),
        Just(Event::MacrodDisconnected),
        Just(Event::MacrodMissing {
            instance_status: None
        }),
        Just(Event::MacrodMissing {
            instance_status: Some(InstanceStatus::Running)
        }),
        Just(Event::MacrodMissing {
            instance_status: Some(InstanceStatus::Stopped)
        }),
        Just(Event::VmCrashed),
        Just(Event::InstanceLost),
        Just(Event::RestartDue),
        Just(Event::HostLost),
        Just(Event::Moved),
        Just(Event::PowerOn),
        Just(Event::PowerOff),
        Just(Event::PowerOnRetry),
        Just(Event::CapacityChanged),
        Just(Event::ReleaseNow),
        Just(Event::OperatorRetry),
        Just(Event::EffectFailed {
            failure: Failure::Create,
            reason: "boom".to_owned()
        }),
    ]
}

/// One host of `capacity` units with computers of the given sizes, driven
/// the way the applier drives them: room is computed from the others.
struct Fleet {
    capacity: u32,
    computers: Vec<(u32, ComputerState)>,
}

impl Fleet {
    fn awake_units(&self) -> u32 {
        self.computers
            .iter()
            .filter(|(_, state)| state.is_awake())
            .map(|(units, _)| units)
            .sum()
    }

    fn apply(&mut self, index: usize, event: &Event, at: DateTime<Utc>) -> Vec<Effect> {
        let (units, state) = &self.computers[index];
        let others = self.awake_units() - if state.is_awake() { *units } else { 0 };
        let context = Context {
            host: HOST,
            enrollment_generation: crate::domain::enrollment::EnrollmentGeneration::new(0),
            now: at,
            host_has_room: others + units <= self.capacity,
        };
        match transition(state, event, context) {
            Ok((next, effects)) => {
                self.computers[index].1 = next;
                effects
            }
            Err(_) => Vec::new(),
        }
    }
}

proptest! {
    #[test]
    fn invariants(
        sizes in proptest::collection::vec(prop_oneof![Just(1u32), Just(2), Just(4)], 1..5),
        steps in proptest::collection::vec((0usize..5, any_event(), 0i64..(60 * 24 * 3)), 1..200),
    ) {
        let mut fleet = Fleet {
            capacity: 4,
            computers: sizes
                .iter()
                .map(|units| {
                    let (state, _) = provision(
                        crate::domain::setup::SetupTimeline::started(now()),
                        None,
                        false,
                        Context {
                            host: HOST,
                            enrollment_generation: crate::domain::enrollment::EnrollmentGeneration::new(0),
                            now: now(),
                            host_has_room: false,
                        },
                    );
                    (*units, state)
                })
                .collect(),
        };
        let mut at = now();

        for (index, event, minutes) in steps {
            let index = index % fleet.computers.len();
            at += Duration::minutes(minutes);
            let before = fleet.computers[index].1.clone();
            let awake_before = fleet.awake_units();
            let effects = fleet.apply(index, &event, at);
            let after = fleet.computers[index].1.clone();
            if before.phase == Phase::Destroying {
                prop_assert_eq!(&after, &before);
                prop_assert!(effects.is_empty());
            }
            if after.phase == Phase::Destroying && before.phase != Phase::Destroying {
                prop_assert!(effects.contains(&Effect::Destroy { host: HOST }), "destroying always destroys the guest and its volume");
                prop_assert!(effects.contains(&Effect::RevokeHarness));
            }
            if effects.iter().any(|effect| matches!(effect, Effect::Start { .. })) {
                prop_assert_eq!(&before.phase, &Phase::Stopped, "start begins from a stopped computer");
            }
            if after.power == Power::Off {
                prop_assert_ne!(&after.phase, &Phase::Running, "declared off but running");
            }
            // A computer that gave up never stopped its guest, so one that
            // recovers counts as awake again even on a full host. Nothing
            // else may push a host over.
            let recovered = super::gave_up(&before.phase) && after.phase == Phase::Running;
            prop_assert!(
                fleet.awake_units() <= fleet.capacity
                    || fleet.awake_units() <= awake_before
                    || recovered,
                "only a recovered guest overcommits a host"
            );
        }
    }
}

mod generation;

mod capacity;

/// A computer that gave up, as a team or an operator retries it.
fn gave_up() -> ComputerState {
    running_on(Phase::Crashed {
        restarts: 3,
        retry: None,
    })
}

#[test]
fn a_team_retry_that_gives_up_again_is_logged_not_paged() {
    let (retried, _) = transition(&gave_up(), &Event::TeamRetry, context(true)).unwrap();
    assert!(retried.retried_by_team);

    let (again, effects) = transition(
        &retried,
        &Event::EffectFailed {
            failure: Failure::Create,
            reason: "create failed".to_owned(),
        },
        context(true),
    )
    .unwrap();

    assert_eq!(
        again.phase,
        Phase::Crashed {
            restarts: 0,
            retry: None,
        }
    );
    assert_eq!(effects, vec![]);
}

#[test]
fn a_give_up_records_why_and_a_retry_clears_it() {
    let (failed, _) =
        transition(&running_on(Phase::Running), &Event::HostLost, context(true)).unwrap();
    assert_eq!(failed.failure, Some(Failure::HostLost));

    let (retried, _) = transition(&failed, &Event::TeamRetry, context(true)).unwrap();
    assert_eq!(retried.failure, None);
}

#[test]
fn a_boot_after_a_team_retry_pages_the_next_give_up_again() {
    let (retried, _) = transition(&gave_up(), &Event::TeamRetry, context(true)).unwrap();
    let (running, _) = transition(&retried, &Event::MacrodConnected, context(true)).unwrap();
    assert_eq!(running.phase, Phase::Running);
    assert!(!running.retried_by_team);

    let (_, effects) = transition(&running, &Event::HostLost, context(true)).unwrap();

    assert_eq!(
        effects,
        vec![Effect::PageOperator {
            reason: "host lost".to_owned(),
        }]
    );
}

#[test]
fn a_retry_after_the_agent_never_started_hands_it_over_on_the_live_connection() {
    let state = ComputerState {
        phase: Phase::Crashed {
            restarts: 0,
            retry: None,
        },
        power: Power::On,
        macrod_connected: true,
        provision_traceparent: None,
        setup: None,
        macrod_misses: 0,
        recent_crashes: vec![],
        power_on_requested: false,
        capacity_wait: None,
        retried_by_team: false,
        failure: Some(Failure::AgentNotStarted),
        awaiting_agent: true,
        first_start_failures: 1,
        agent_handed_over: true,
    };

    let (next, effects) = transition(&state, &Event::OperatorRetry, context(true)).unwrap();

    assert_eq!(next.phase, Phase::Running);
    assert!(next.macrod_connected);
    assert_eq!(next.failure, None);
    assert_eq!(next.first_start_failures, 1);
    assert_eq!(
        effects,
        vec![
            Effect::DeliverAgent,
            Effect::ScheduleTimer {
                kind: TimerKind::AgentStartDue,
                at: now() + AGENT_START_DEADLINE,
            },
            Effect::ScheduleTimer {
                kind: TimerKind::AgentRedeliver,
                at: now() + AGENT_REDELIVERY,
            },
        ]
    );
}

#[test]
fn a_retry_of_a_live_guest_without_an_agent_only_clears_the_give_up() {
    let state = ComputerState {
        phase: Phase::Crashed {
            restarts: 0,
            retry: None,
        },
        power: Power::On,
        macrod_connected: true,
        provision_traceparent: None,
        setup: None,
        macrod_misses: 2,
        recent_crashes: vec![],
        power_on_requested: false,
        capacity_wait: None,
        retried_by_team: false,
        failure: Some(Failure::AgentNotStarted),
        awaiting_agent: false,
        first_start_failures: 0,
        agent_handed_over: false,
    };

    let (next, effects) = transition(&state, &Event::TeamRetry, context(true)).unwrap();

    assert_eq!(next.phase, Phase::Running);
    assert_eq!(next.macrod_misses, 0);
    assert!(next.retried_by_team);
    assert_eq!(effects, vec![]);
}

#[test]
fn an_operator_retry_still_pages_a_later_give_up() {
    let (retried, _) = transition(&gave_up(), &Event::OperatorRetry, context(true)).unwrap();
    assert!(!retried.retried_by_team);
}

#[test]
fn a_state_row_written_before_team_retries_still_decodes() {
    let mut row = serde_json::to_value(running_on(Phase::Running)).unwrap();
    row.as_object_mut().unwrap().remove("retried_by_team");

    let state: ComputerState = serde_json::from_value(row).unwrap();

    assert!(!state.retried_by_team);
}

#[test]
fn a_team_retry_of_a_powered_off_computer_leaves_nothing_to_unpage() {
    let mut off = gave_up();
    off.power = Power::Off;

    let (stopped, _) = transition(&off, &Event::TeamRetry, context(true)).unwrap();

    // It does not boot, so nothing would clear the mark before a later
    // give-up, which must page.
    assert_eq!(stopped.phase, Phase::Stopped);
    assert!(!stopped.retried_by_team);
}

#[test]
fn a_running_computer_that_moved_boots_on_its_new_host() {
    let running = ComputerState {
        macrod_connected: true,
        macrod_misses: 2,
        ..running_on(Phase::Running)
    };

    let (moved, effects) = transition(&running, &Event::Moved, context(true)).unwrap();

    assert_eq!(moved.phase, Phase::Booting);
    assert!(!moved.macrod_connected);
    assert_eq!(moved.macrod_misses, 0);
    assert_eq!(
        effects,
        vec![
            Effect::Restart { host: HOST },
            Effect::ScheduleTimer {
                kind: TimerKind::MacrodMissing,
                at: now() + MACROD_GRACE,
            },
        ]
    );
    // Verification is macrod connecting on the new host.
    let (connected, _) = transition(&moved, &Event::MacrodConnected, context(true)).unwrap();
    assert_eq!(connected.phase, Phase::Running);
}

#[test]
fn a_stopped_computer_that_moved_stays_stopped() {
    let stopped = ComputerState {
        power: Power::Off,
        ..running_on(Phase::Stopped)
    };

    let (moved, effects) = transition(&stopped, &Event::Moved, context(true)).unwrap();

    assert_eq!(moved.phase, Phase::Stopped);
    assert_eq!(effects, vec![]);
}

#[test]
fn a_computer_still_being_created_cannot_move() {
    let creating = running_on(Phase::Provisioning { start: true });

    assert_eq!(
        transition(&creating, &Event::Moved, context(true)),
        Err(Rejected::NotMovable)
    );
}
