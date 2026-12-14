use std::num::NonZeroU16;

use crate::core::resources::{
    ExpectedResources, IoError, MAX_IO, MemorySize, MemorySizeError, Placement, PlacementError,
    parse_io,
};

#[test]
fn memory_size_parses_binary_units_case_insensitively() {
    let kib = 1024u64;
    let mib = 1024 * kib;
    let gib = 1024 * mib;
    let tib = 1024 * gib;

    for (input, expected) in [
        ("1K", kib),
        ("1k", kib),
        ("4Ki", 4 * kib),
        ("4kib", 4 * kib),
        ("4KiB", 4 * kib),
        ("512M", 512 * mib),
        ("512m", 512 * mib),
        ("512Mi", 512 * mib),
        ("512MiB", 512 * mib),
        ("512MIB", 512 * mib),
        ("16G", 16 * gib),
        ("16g", 16 * gib),
        ("16Gi", 16 * gib),
        ("16GiB", 16 * gib),
        ("64G", 64 * gib),
        ("2T", 2 * tib),
        ("2Ti", 2 * tib),
        ("2TiB", 2 * tib),
    ] {
        let parsed: MemorySize = input.parse().unwrap_or_else(|e| panic!("{input}: {e}"));
        assert_eq!(parsed.bytes(), expected, "{input}");
    }
}

#[test]
fn memory_size_rejects_empty_zero_invalid_format_and_overflow() {
    assert_eq!("".parse::<MemorySize>(), Err(MemorySizeError::Empty));

    for zero in ["0K", "0M", "0G", "00MiB", "0t"] {
        assert_eq!(
            zero.parse::<MemorySize>(),
            Err(MemorySizeError::Zero(zero.to_string())),
            "{zero}"
        );
    }

    for malformed in [
        "1024", "G", "MiB", "-16G", "+16G", "16 G", " 16G", "16G ", "1.5G", "16GB", "16MB", "16KB",
        "16B", "16X",
    ] {
        assert_eq!(
            malformed.parse::<MemorySize>(),
            Err(MemorySizeError::Format(malformed.to_string())),
            "{malformed}"
        );
    }

    // 17179869183 GiB fits in u64; 17179869184 GiB is 2^64 bytes and overflows.
    assert!("17179869183G".parse::<MemorySize>().is_ok());
    for huge in ["17179869184G", "16777216T", "99999999999999999999999G"] {
        assert_eq!(
            huge.parse::<MemorySize>(),
            Err(MemorySizeError::Overflow(huge.to_string())),
            "{huge}"
        );
    }
}

#[test]
fn placement_defaults_to_local_only_and_parses_kebab_case() {
    assert_eq!(Placement::default(), Placement::LocalOnly);
    assert_eq!(Placement::Any.as_str(), "any");
    assert_eq!(Placement::LocalOnly.as_str(), "local-only");
    assert_eq!("any".parse::<Placement>(), Ok(Placement::Any));
    assert_eq!("local-only".parse::<Placement>(), Ok(Placement::LocalOnly));

    for bad in ["", "local", "LocalOnly", "ANY", "remote"] {
        assert_eq!(
            bad.parse::<Placement>(),
            Err(PlacementError(bad.to_string())),
            "{bad}"
        );
    }
}

#[test]
fn expected_resources_defaults_to_all_none_and_local_only_placement() {
    let omitted = ExpectedResources::default();
    assert_eq!(omitted.cpus, None);
    assert_eq!(omitted.memory, None);
    assert_eq!(omitted.io, None);
    assert_eq!(omitted.placement, None);
    assert_eq!(omitted.placement.unwrap_or_default(), Placement::LocalOnly);

    let remote = ExpectedResources {
        cpus: NonZeroU16::new(16),
        memory: Some("32G".parse().unwrap()),
        io: Some(1),
        placement: Some(Placement::Any),
    };
    assert_eq!(remote.placement.unwrap_or_default(), Placement::Any);
}

#[test]
fn parse_io_accepts_zero_through_max_and_rejects_others() {
    for valid in 0..=MAX_IO {
        assert_eq!(parse_io(&valid.to_string()), Ok(valid));
    }
    for invalid in ["", "-1", "+1", "17", "255", "256", "abc"] {
        assert_eq!(parse_io(invalid), Err(IoError(invalid.to_string())));
    }
}
