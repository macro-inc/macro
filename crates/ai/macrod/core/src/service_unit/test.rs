use std::path::PathBuf;

use super::*;

#[test]
fn profile_validation_rejects_xml_shell_path_and_flag_injections() {
    for valid in ["work", "team_1", "dev-machine-2", "a", "_local"] {
        assert_eq!(
            ServiceProfile::try_new(valid)
                .expect("valid profile")
                .as_str(),
            valid
        );
    }

    for invalid in [
        "",
        "-leading-dash",
        "../escape",
        "foo/bar",
        r"foo\bar",
        "Upper",
        "has space",
        "bad<xml>&\"'",
        "semi;colon",
        "pipe|cmd",
        "line\nbreak",
        "dollar$var",
        "percent%h",
        &"a".repeat(MAX_PROFILE_NAME_LEN + 1),
    ] {
        assert!(
            ServiceProfile::try_new(invalid).is_err(),
            "expected profile `{invalid}` to be rejected"
        );
    }
}

#[test]
fn launchd_plist_renders_default_and_named_profile_and_escapes_xml() {
    let default_spec = ServiceUnitSpec {
        macrod_bin: "/Users/demo/.local/bin/macrod".to_owned(),
        profile: None,
        log_path: Some("/Users/demo/.macrod/macrod.log".to_owned()),
        windows_user_id: None,
    };
    let plist = render_launchd_plist(&default_spec).expect("plist ok");
    assert_eq!(
        launchd_plist_relative_path(None),
        PathBuf::from("Library/LaunchAgents/com.macro.macrod.plist")
    );
    assert!(plist.contains("<string>com.macro.macrod</string>"));
    assert!(plist.contains("<string>/Users/demo/.local/bin/macrod</string>"));
    assert!(plist.contains("<string>service</string>"));
    assert!(plist.contains("<string>--ignore-stdin-eof</string>"));
    assert!(!plist.contains("--profile"));
    assert!(plist.contains("<key>RunAtLoad</key>\n    <true/>"));
    assert!(plist.contains("<key>SuccessfulExit</key>\n        <false/>"));
    assert!(plist.contains("<string>/Users/demo/.macrod/macrod.log</string>"));

    // XML special characters in binary or log path MUST be escaped.
    let special_spec = ServiceUnitSpec {
        macrod_bin: "/Users/a&b <c>/bin/macrod".to_owned(),
        profile: Some(ServiceProfile::try_new("work").unwrap()),
        log_path: Some("/Users/a&b \"quote\"/.macrod/macrod-work.log".to_owned()),
        windows_user_id: None,
    };
    let special_plist = render_launchd_plist(&special_spec).expect("escaped plist ok");
    assert_eq!(
        launchd_plist_relative_path(special_spec.profile.as_ref()),
        PathBuf::from("Library/LaunchAgents/com.macro.macrod.work.plist")
    );
    assert!(special_plist.contains("<string>com.macro.macrod.work</string>"));
    assert!(special_plist.contains("<string>--profile</string>\n        <string>work</string>"));
    assert!(special_plist.contains("<string>/Users/a&amp;b &lt;c&gt;/bin/macrod</string>"));
    assert!(
        special_plist
            .contains("<string>/Users/a&amp;b &quot;quote&quot;/.macrod/macrod-work.log</string>")
    );

    // Control characters (newline injection) rejected.
    let bad = ServiceUnitSpec {
        macrod_bin: "/bin/macrod\n<key>Evil</key>".to_owned(),
        profile: None,
        log_path: Some("/tmp/log".to_owned()),
        windows_user_id: None,
    };
    assert!(render_launchd_plist(&bad).is_err());

    assert_eq!(
        launchctl_bootstrap_args(
            501,
            "/Users/demo/Library/LaunchAgents/com.macro.macrod.plist"
        ),
        vec![
            "bootstrap",
            "gui/501",
            "/Users/demo/Library/LaunchAgents/com.macro.macrod.plist",
        ]
    );
    assert_eq!(
        launchctl_bootout_args(501, special_spec.profile.as_ref()),
        vec!["bootout", "gui/501/com.macro.macrod.work"]
    );
}

#[test]
fn systemd_unit_renders_and_escapes_specifiers_quotes_and_spaces() {
    let default_spec = ServiceUnitSpec {
        macrod_bin: "/home/demo/.local/bin/macrod".to_owned(),
        profile: None,
        log_path: None,
        windows_user_id: None,
    };
    let unit = render_systemd_unit(&default_spec).expect("systemd unit ok");
    assert_eq!(
        systemd_unit_relative_path(None),
        PathBuf::from("systemd/user/macrod.service")
    );
    assert!(unit.contains("ConditionPathExists=%h/.macrod/macrod.toml\n"));
    assert!(
        unit.contains("ExecStart=\"/home/demo/.local/bin/macrod\" service --ignore-stdin-eof\n")
    );
    assert!(unit.contains("Restart=on-failure\n"));
    assert!(unit.contains("RestartSec=5\n"));
    assert!(unit.contains("WantedBy=default.target\n"));

    let tricky_spec = ServiceUnitSpec {
        macrod_bin: r#"/home/my user/100% $HOME "dir"\bin/macrod"#.to_owned(),
        profile: Some(ServiceProfile::try_new("work-1").unwrap()),
        log_path: None,
        windows_user_id: None,
    };
    let tricky = render_systemd_unit(&tricky_spec).expect("escaped unit ok");
    assert_eq!(
        systemd_unit_relative_path(tricky_spec.profile.as_ref()),
        PathBuf::from("systemd/user/macrod-work-1.service")
    );
    assert!(tricky.contains("ConditionPathExists=%h/.macrod/profiles/work-1.toml\n"));
    assert!(tricky.contains(
        r#"ExecStart="/home/my user/100%% $$HOME \"dir\"\\bin/macrod" service --ignore-stdin-eof --profile work-1"#
    ));

    // Newline injection rejected.
    let injected = ServiceUnitSpec {
        macrod_bin: "/bin/macrod\nExecStartPost=/bin/evil".to_owned(),
        profile: None,
        log_path: None,
        windows_user_id: None,
    };
    assert!(render_systemd_unit(&injected).is_err());

    assert!(is_systemd_bus_unavailable(
        "Failed to connect to bus: No medium found"
    ));
    assert!(is_systemd_bus_unavailable(
        "System has not been booted with systemd as init system (PID 1). Can't operate."
    ));
    assert!(!is_systemd_bus_unavailable(
        "Unit macrod.service could not be found."
    ));
}

#[test]
fn windows_task_xml_uses_utf16_user_id_and_schtasks_args_safely() {
    assert_eq!(
        format_windows_user_id(Some("WORKSTATION"), Some("demo")),
        Some(r"WORKSTATION\demo".to_owned())
    );
    assert_eq!(
        format_windows_user_id(Some(" "), Some("demo")),
        Some("demo".to_owned())
    );
    assert_eq!(format_windows_user_id(Some("DOM"), None), None);

    let missing_user = ServiceUnitSpec {
        macrod_bin: r"C:\Users\demo\AppData\Local\Programs\macrod\macrod.exe".to_owned(),
        profile: None,
        log_path: None,
        windows_user_id: None,
    };
    assert_eq!(
        render_windows_task_xml(&missing_user),
        Err(ServiceUnitError::MissingWindowsUserId)
    );

    let spec = ServiceUnitSpec {
        macrod_bin: r"C:\Users\demo & co\AppData\Local\Programs\macrod\macrod.exe".to_owned(),
        profile: Some(ServiceProfile::try_new("laptop").unwrap()),
        log_path: None,
        windows_user_id: Some(r"CORP&CO\demo<1>".to_owned()),
    };
    let xml = render_windows_task_xml(&spec).expect("windows xml ok");
    assert_eq!(windows_task_name(None), "Macrod");
    assert_eq!(windows_task_name(spec.profile.as_ref()), "Macrod-laptop");
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n"));
    assert!(xml.contains(
        "<LogonTrigger>\n      <Enabled>true</Enabled>\n      <UserId>CORP&amp;CO\\demo&lt;1&gt;</UserId>\n    </LogonTrigger>"
    ));
    assert!(
        xml.contains(
            "<Principal id=\"Author\">\n      <UserId>CORP&amp;CO\\demo&lt;1&gt;</UserId>"
        )
    );
    assert!(xml.contains("<Hidden>true</Hidden>"));
    assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
    assert!(xml.contains("<RestartOnFailure>"));
    assert!(xml.contains(
        r"<Command>C:\Users\demo &amp; co\AppData\Local\Programs\macrod\macrod.exe</Command>"
    ));
    assert!(xml.contains("<Arguments>service --ignore-stdin-eof --profile laptop</Arguments>"));

    // Verify UTF-16LE BOM encoding round-trips cleanly back to the exact XML.
    let encoded = encode_utf16le_bom(&xml);
    assert_eq!(&encoded[..2], &[0xFF, 0xFE]);
    let units: Vec<u16> = encoded[2..]
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect();
    assert_eq!(String::from_utf16(&units).unwrap(), xml);

    let create_args =
        schtasks_create_args(spec.profile.as_ref(), r"C:\Temp\macrod.xml").expect("args ok");
    assert_eq!(
        create_args,
        vec![
            "/Create",
            "/F",
            "/TN",
            "Macrod-laptop",
            "/XML",
            r"C:\Temp\macrod.xml",
        ]
    );
    assert_eq!(
        schtasks_delete_args(None),
        vec!["/Delete", "/F", "/TN", "Macrod"]
    );
    assert_eq!(
        schtasks_query_args(spec.profile.as_ref()),
        vec!["/Query", "/TN", "Macrod-laptop", "/FO", "LIST"]
    );
    assert!(schtasks_create_args(None, "C:\\Temp\\bad\n.xml").is_err());
}
