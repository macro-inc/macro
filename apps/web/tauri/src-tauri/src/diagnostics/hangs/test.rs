use std::time::Duration;

use super::*;

const SLICE: Duration = Duration::from_millis(500);

fn waits(watch: &mut HangWatch, slices: usize) -> usize {
    (0..slices)
        .filter(|_| watch.waited(SLICE, SLICE) == Step::Sample)
        .count()
}

#[test]
fn a_prompt_answer_is_no_hang() {
    let mut watch = HangWatch::default();
    assert_eq!(watch.waited(Duration::from_millis(3), SLICE), Step::Wait);
    assert_eq!(watch.hang(), None);
}

#[test]
fn a_block_past_the_threshold_is_sampled_then_resampled() {
    let mut watch = HangWatch::default();
    // 1.5 s: under the threshold.
    assert_eq!(waits(&mut watch, 3), 0);
    assert_eq!(watch.hang(), None);
    // 2 s: first sample.
    assert_eq!(watch.waited(SLICE, SLICE), Step::Sample);
    // Up to 5.5 s: none; 6 s: the next.
    assert_eq!(waits(&mut watch, 7), 0);
    assert_eq!(watch.waited(SLICE, SLICE), Step::Sample);
    assert_eq!(watch.hang(), Some(Duration::from_secs(6)));
}

#[test]
fn a_suspended_process_reports_nothing() {
    let mut watch = HangWatch::default();
    waits(&mut watch, 2);
    // The wait came back a minute late: the app was in the background.
    assert_eq!(watch.waited(Duration::from_secs(60), SLICE), Step::Wait);
    assert_eq!(waits(&mut watch, 10), 0);
    assert_eq!(watch.hang(), None);
}

#[test]
fn samples_keep_the_first_and_the_latest_different_stack() {
    let stack = |frame: &str| vec![frame.to_owned()];
    let mut samples = Samples::default();
    samples.push(stack("a"));
    samples.push(stack("b"));
    samples.push(stack("c"));
    let hang = samples.into_hang(10, Duration::from_millis(2500), |stack| stack);
    assert_eq!(hang.stack, stack("a"));
    assert_eq!(hang.later_stack, Some(stack("c")));
    assert_eq!(hang.duration_ms, 2500);

    let mut same = Samples::default();
    same.push(stack("a"));
    same.push(stack("b"));
    same.push(stack("a"));
    assert_eq!(
        same.into_hang(0, HANG_THRESHOLD, |stack| stack).later_stack,
        None
    );
}

#[test]
fn the_buffer_drains_and_keeps_the_newest() {
    let mut buffer = HangBuffer::default();
    for started_at_ms in 0..20 {
        buffer.push(Samples::<Vec<String>>::default().into_hang(
            started_at_ms,
            HANG_THRESHOLD,
            |stack| stack,
        ));
    }
    let taken = buffer.take();
    assert_eq!(taken.len(), 16);
    assert_eq!(taken[0].started_at_ms, 4);
    assert!(buffer.take().is_empty());
}

/// UPDATE_NATIVE_DIAGNOSTIC_TYPES=1 cargo test ... main_thread_hang_wire_types
#[test]
fn main_thread_hang_wire_types() {
    let generated = specta_typescript::Typescript::default()
        .export(
            &specta::Types::default().register::<MainThreadHang>(),
            specta_serde::Format,
        )
        .expect("export hang wire types");
    let generated = generated
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src/observability/generated/native-hangs.ts");
    if std::env::var_os("UPDATE_NATIVE_DIAGNOSTIC_TYPES").is_some() {
        std::fs::write(&output, &generated).expect("write types");
    }
    assert_eq!(
        std::fs::read_to_string(output).expect("generated types"),
        generated
    );
}
