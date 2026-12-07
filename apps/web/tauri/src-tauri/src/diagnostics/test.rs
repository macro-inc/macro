use super::*;

#[test]
fn termination_evidence_survives_multiple_frontend_reads() {
    let mut state = WebContentDiagnostics::default();
    assert_eq!(state.terminations, 0);
    assert_eq!(state.last_termination_ms, None);
    state.record_termination(123);
    let first = serde_json::to_value(&state).unwrap();
    assert_eq!(first["terminations"], 1);
    assert_eq!(first["lastTerminationMs"], 123);
    assert_eq!(serde_json::to_value(&state).unwrap(), first);
    state.record_termination(456);
    assert_eq!(state.terminations, 2);
    assert_eq!(state.last_termination_ms, Some(456));
}

fn sample() -> MemorySample {
    MemorySample {
        sequence: 0,
        timestamp_ms: 1,
        processes: vec![],
        frontend_status: FrontendStatus::Unavailable,
        error: None,
    }
}

#[test]
fn reads_resume_without_duplicates_and_report_evicted_samples() {
    let mut buffer = SampleBuffer::default();
    for _ in 0..MAX_SAMPLES + 2 {
        buffer.push(sample());
    }
    let (samples, dropped) = buffer.read(0);
    assert_eq!(samples.len(), MAX_SAMPLES);
    assert_eq!(dropped, 2);
    assert_eq!(samples.first().unwrap().sequence, 3);
    let (samples, dropped) = buffer.read(MAX_SAMPLES as u64 + 1);
    assert_eq!(samples.len(), 1);
    assert_eq!(dropped, 0);
    assert_eq!(samples[0].sequence, MAX_SAMPLES as u64 + 2);
    assert!(buffer.read(MAX_SAMPLES as u64 + 2).0.is_empty());
}

#[test]
fn only_known_webkit_executables_are_classified() {
    let classify = |path: &str| process_roles::role_for_path(path, "Macro");
    assert_eq!(
        classify("/System/Library/com.apple.WebKit.WebContent"),
        Some(ProcessRole::WebContent)
    );
    assert_eq!(
        classify("/System/Library/com.apple.WebKit.WebContent.CaptivePortal"),
        Some(ProcessRole::WebContent)
    );
    assert_eq!(
        classify("/System/Library/com.apple.WebKit.GPU"),
        Some(ProcessRole::Gpu)
    );
    assert_eq!(
        classify("/System/Library/com.apple.WebKit.Networking"),
        Some(ProcessRole::Network)
    );
    assert_eq!(classify("/tmp/not-com.apple.WebKit.WebContent"), None);
}

const CEF_FRAMEWORKS: &str = "/Applications/Macro.app/Contents/Frameworks";

#[test]
fn chromium_helpers_of_this_app_are_classified_by_process_type() {
    let classify = |helper: &str| {
        process_roles::role_for_path(
            &format!("{CEF_FRAMEWORKS}/{helper}.app/Contents/MacOS/{helper}"),
            "Macro",
        )
    };
    assert_eq!(
        classify("Macro Helper (Renderer)"),
        Some(ProcessRole::WebContent)
    );
    assert_eq!(classify("Macro Helper (GPU)"), Some(ProcessRole::Gpu));
    assert_eq!(classify("Macro Helper"), Some(ProcessRole::Utility));
    assert_eq!(
        classify("Macro Helper (Plugin)"),
        Some(ProcessRole::Utility)
    );
    assert_eq!(
        classify("Macro Helper (Alerts)"),
        Some(ProcessRole::Utility)
    );
}

#[test]
fn other_apps_and_the_host_itself_are_not_helpers() {
    let classify = |path: &str| process_roles::role_for_path(path, "Macro");
    assert_eq!(
        classify("/Applications/Macro.app/Contents/MacOS/Macro"),
        None
    );
    assert_eq!(
        classify(
            "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Versions/131.0.6778.86/Helpers/Google Chrome Helper (Renderer).app/Contents/MacOS/Google Chrome Helper (Renderer)"
        ),
        None
    );
    assert_eq!(
        classify(&format!(
            "{CEF_FRAMEWORKS}/Macro Helper (Unknown).app/Contents/MacOS/Macro Helper (Unknown)"
        )),
        None
    );
    assert_eq!(
        classify(
            "/Applications/Macro Dev.app/Contents/Frameworks/Macro Dev Helper (Renderer).app/Contents/MacOS/Macro Dev Helper (Renderer)"
        ),
        None
    );
}

fn process(pid: u32, role: ProcessRole) -> ProcessMemory {
    ProcessMemory {
        pid,
        role,
        resident_bytes: 1,
        footprint_bytes: 1,
    }
}

#[test]
fn frontend_is_covered_by_a_measured_renderer_and_partial_when_a_helper_read_fails() {
    let chromium = [
        process(1, ProcessRole::Native),
        process(2, ProcessRole::WebContent),
        process(3, ProcessRole::Gpu),
        process(4, ProcessRole::Utility),
    ];
    assert_eq!(
        process_roles::frontend_status(&chromium, false),
        FrontendStatus::Available
    );
    assert_eq!(
        process_roles::frontend_status(&chromium, true),
        FrontendStatus::Partial
    );
    let without_renderer = [
        process(1, ProcessRole::Native),
        process(3, ProcessRole::Gpu),
        process(4, ProcessRole::Utility),
    ];
    assert_eq!(
        process_roles::frontend_status(&without_renderer, false),
        FrontendStatus::Unavailable
    );
}

#[cfg(target_os = "macos")]
#[test]
fn sampler_reports_native_memory_or_an_explicit_error_without_fabricating_frontend_usage() {
    let sample = macos::sample(std::process::id());
    if let Some(native) = sample
        .processes
        .iter()
        .find(|p| p.role == ProcessRole::Native)
    {
        assert!(native.resident_bytes > 0);
        assert!(native.footprint_bytes > 0);
    } else {
        assert!(sample.error.is_some());
    }
    assert_eq!(sample.frontend_status, FrontendStatus::Unavailable);
    assert!(
        sample
            .processes
            .iter()
            .all(|p| p.role == ProcessRole::Native)
    );
}
