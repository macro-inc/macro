use super::*;

fn build_single_entry_zip(name: &str, payload: &[u8], compress: bool) -> Vec<u8> {
    let mut writer = ZipWriter::new();
    writer
        .add(
            name,
            WriteData::Fresh {
                data: payload,
                compress,
            },
        )
        .expect("add entry");
    writer.finish().expect("finish zip")
}

#[test]
fn zip_roundtrip_and_raw_passthrough_preserve_compressed_bytes() {
    let payload = b"hello world ".repeat(64);
    let archive_bytes = build_single_entry_zip("a/test.xml", &payload, true);

    let archive = ZipArchive::parse(&archive_bytes, PackageLimits::default()).expect("parse zip");
    assert_eq!(archive.entries().len(), 1);
    let entry = &archive.entries()[0];
    let original_raw = archive.raw_data(entry).to_vec();
    let inflated = inflate_entry(entry, &original_raw, PackageLimits::default()).expect("inflate");
    assert_eq!(inflated, payload);

    // Repack via raw passthrough and verify exact compressed bytes remain identical.
    let mut writer2 = ZipWriter::new();
    writer2
        .add(
            &entry.name,
            WriteData::Raw {
                entry,
                raw: &original_raw,
            },
        )
        .expect("add raw");
    let repacked = writer2.finish().expect("finish repacked");
    let archive2 = ZipArchive::parse(&repacked, PackageLimits::default()).expect("parse repacked");
    assert_eq!(archive2.raw_data(&archive2.entries()[0]), original_raw);
}

#[test]
fn zip_rejects_limits_corrupt_crc_and_ole_magic() {
    assert!(matches!(
        ZipArchive::parse(&[0xD0, 0xCF, 0x11, 0xE0, 0, 0], PackageLimits::default()),
        Err(OpcError::Unsupported(_))
    ));
    assert!(matches!(
        ZipArchive::parse(b"not a zip", PackageLimits::default()),
        Err(OpcError::Zip(_))
    ));

    let payload = vec![b'A'; 4096];
    let bytes = build_single_entry_zip("big.xml", &payload, true);

    // Enforce max_part_size limit on declared size.
    let tiny_limits = PackageLimits {
        max_entries: 10,
        max_part_size: 1024,
        max_total_size: 2048,
    };
    assert!(matches!(
        ZipArchive::parse(&bytes, tiny_limits),
        Err(OpcError::LimitExceeded(_))
    ));

    // Enforce max_entries limit.
    let zero_entries = PackageLimits {
        max_entries: 0,
        max_part_size: 10_000,
        max_total_size: 10_000,
    };
    assert!(matches!(
        ZipArchive::parse(&bytes, zero_entries),
        Err(OpcError::LimitExceeded(_))
    ));

    // Corrupt CRC triggers Zip error on inflation.
    let archive = ZipArchive::parse(&bytes, PackageLimits::default()).expect("parse");
    let mut bad_entry = archive.entries()[0].clone();
    bad_entry.crc32 ^= 0xFFFF_FFFF;
    assert!(matches!(
        inflate_entry(
            &bad_entry,
            archive.raw_data(&archive.entries()[0]),
            PackageLimits::default()
        ),
        Err(OpcError::Zip(_))
    ));
}

#[test]
fn zip_rejects_overflowing_offsets_without_panicking() {
    // 1. Crafted ZIP64 locator with offset = u64::MAX must return Err(OpcError::Zip), never panic.
    let mut zip64_overflow = Vec::new();
    // ZIP64 locator (20 bytes) with relative offset of ZIP64 EOCD = u64::MAX
    zip64_overflow.extend_from_slice(&ZIP64_LOCATOR_SIG.to_le_bytes());
    zip64_overflow.extend_from_slice(&0u32.to_le_bytes());
    zip64_overflow.extend_from_slice(&u64::MAX.to_le_bytes());
    zip64_overflow.extend_from_slice(&1u32.to_le_bytes());
    // EOCD (22 bytes) with ZIP64 sentinels
    zip64_overflow.extend_from_slice(&EOCD_SIG.to_le_bytes());
    zip64_overflow.extend_from_slice(&0u16.to_le_bytes());
    zip64_overflow.extend_from_slice(&0u16.to_le_bytes());
    zip64_overflow.extend_from_slice(&0xFFFFu16.to_le_bytes());
    zip64_overflow.extend_from_slice(&0xFFFFu16.to_le_bytes());
    zip64_overflow.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    zip64_overflow.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    zip64_overflow.extend_from_slice(&0u16.to_le_bytes());
    assert!(matches!(
        ZipArchive::parse(&zip64_overflow, PackageLimits::default()),
        Err(OpcError::Zip(_))
    ));

    // 2. Crafted 32-bit CD with local_offset = 0xFFFF_FFFE (overflows on 32-bit / out-of-bounds on 64-bit).
    let mut bad_local = build_single_entry_zip("a.xml", b"<a/>", false);
    let cd_pos = bad_local
        .windows(4)
        .position(|w| w == CENTRAL_HEADER_SIG.to_le_bytes())
        .expect("cd header");
    bad_local[cd_pos + 42..cd_pos + 46].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    assert!(matches!(
        ZipArchive::parse(&bad_local, PackageLimits::default()),
        Err(OpcError::Zip(_))
    ));
}

#[test]
fn zip_cross_checks_local_header_against_central_directory() {
    let valid = build_single_entry_zip("doc/a.xml", b"<a/>", false);

    // Mismatched local filename.
    let mut bad_name = valid.clone();
    bad_name[30..39].copy_from_slice(b"doc/b.xml");
    assert!(matches!(
        ZipArchive::parse(&bad_name, PackageLimits::default()),
        Err(OpcError::Zip(_))
    ));

    // Mismatched local compression method.
    let mut bad_method = valid.clone();
    bad_method[8..10].copy_from_slice(&METHOD_DEFLATE.to_le_bytes());
    assert!(matches!(
        ZipArchive::parse(&bad_method, PackageLimits::default()),
        Err(OpcError::Zip(_))
    ));

    // Local encrypted flag set when CD flag is clear.
    let mut local_encrypted = valid.clone();
    local_encrypted[6..8].copy_from_slice(&FLAG_ENCRYPTED.to_le_bytes());
    assert!(matches!(
        ZipArchive::parse(&local_encrypted, PackageLimits::default()),
        Err(OpcError::Unsupported(_))
    ));

    // Mismatched local CRC-32 when data descriptor bit is clear.
    let mut bad_crc = valid;
    bad_crc[14] ^= 0xFF;
    assert!(matches!(
        ZipArchive::parse(&bad_crc, PackageLimits::default()),
        Err(OpcError::Zip(_))
    ));
}

#[test]
fn zip_rejects_stored_size_mismatch_and_spoofed_deflate_bomb() {
    // 1. METHOD_STORED with compressed_size != uncompressed_size rejected in parse() and inflate_entry().
    let mut stored_mismatch = build_single_entry_zip("raw.bin", &[0u8; 32], false);
    let cd_pos = stored_mismatch
        .windows(4)
        .position(|w| w == CENTRAL_HEADER_SIG.to_le_bytes())
        .expect("cd header");
    // Lie in both local and central header uncompressed_size = 1 while compressed_size = 32.
    stored_mismatch[22..26].copy_from_slice(&1u32.to_le_bytes());
    stored_mismatch[cd_pos + 24..cd_pos + 28].copy_from_slice(&1u32.to_le_bytes());
    assert!(matches!(
        ZipArchive::parse(&stored_mismatch, PackageLimits::default()),
        Err(OpcError::Zip(_))
    ));

    let fake_stored = ZipEntry {
        name: "raw.bin".into(),
        method: METHOD_STORED,
        crc32: 0,
        compressed_size: 32,
        uncompressed_size: 1,
        mod_time: 0,
        mod_date: DOS_EPOCH_DATE,
        data_start: 0,
    };
    assert!(matches!(
        inflate_entry(&fake_stored, &[0u8; 32], PackageLimits::default()),
        Err(OpcError::Zip(_))
    ));

    // 2. Spoofed-header DEFLATE ZIP bomb: declared uncompressed_size = 64, actual payload = 8192 bytes.
    let bomb_payload = vec![b'Z'; 8192];
    let deflated = miniz_oxide::deflate::compress_to_vec(&bomb_payload, DEFLATE_LEVEL);
    let spoofed_entry = ZipEntry {
        name: "bomb.xml".into(),
        method: METHOD_DEFLATE,
        crc32: crc32(&bomb_payload),
        compressed_size: deflated.len() as u64,
        uncompressed_size: 64,
        mod_time: 0,
        mod_date: DOS_EPOCH_DATE,
        data_start: 0,
    };
    assert!(matches!(
        inflate_entry(&spoofed_entry, &deflated, PackageLimits::default()),
        Err(OpcError::LimitExceeded(_))
    ));
}

#[test]
fn zip_counts_directory_records_against_eocd_entry_count() {
    let mut writer = ZipWriter::new();
    writer
        .add(
            "dir/",
            WriteData::Fresh {
                data: &[],
                compress: false,
            },
        )
        .expect("add dir");
    writer
        .add(
            "dir/file.xml",
            WriteData::Fresh {
                data: b"<ok/>",
                compress: false,
            },
        )
        .expect("add file");
    let bytes = writer.finish().expect("finish");

    let archive = ZipArchive::parse(&bytes, PackageLimits::default()).expect("parse with dir");
    assert_eq!(archive.entries().len(), 1);
    assert_eq!(archive.entries()[0].name, "dir/file.xml");
}
