use super::*;

fn bx(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = u32::try_from(payload.len() + 8)
        .unwrap()
        .to_be_bytes()
        .to_vec();
    bytes.extend_from_slice(kind);
    bytes.extend_from_slice(payload);
    bytes
}

fn full(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut payload = vec![version];
    payload.extend_from_slice(&flags.to_be_bytes()[1..]);
    payload.extend_from_slice(body);
    bx(kind, &payload)
}

fn ispe(width: u32, height: u32) -> Vec<u8> {
    full(
        b"ispe",
        0,
        0,
        &[width.to_be_bytes(), height.to_be_bytes()].concat(),
    )
}

/// An iPhone-style photo: a grid item (1) made of 512 px tiles (2, 3), each
/// with its own `ispe`; the grid is the primary item.
fn heic(brand: &[u8; 4], rotation: Option<u8>) -> Vec<u8> {
    let mut properties = vec![ispe(512, 512), ispe(4032, 3024)];
    let mut grid = vec![0x80 | 2];
    if let Some(angle) = rotation {
        properties.push(bx(b"irot", &[angle]));
        grid.push(3);
    }
    let ipco = bx(b"ipco", &properties.concat());
    let mut entries = 3u32.to_be_bytes().to_vec();
    entries.extend_from_slice(&1u16.to_be_bytes());
    entries.push(u8::try_from(grid.len()).unwrap());
    entries.extend_from_slice(&grid);
    for tile in [2u16, 3] {
        entries.extend_from_slice(&tile.to_be_bytes());
        entries.extend_from_slice(&[1, 0x80 | 1]);
    }
    let ipma = full(b"ipma", 0, 0, &entries);
    let meta = full(
        b"meta",
        0,
        0,
        &[
            full(b"hdlr", 0, 0, &[0; 4]),
            full(b"pitm", 0, 0, &1u16.to_be_bytes()),
            bx(b"iprp", &[ipco, ipma].concat()),
        ]
        .concat(),
    );
    let mut ftyp = brand.to_vec();
    ftyp.extend_from_slice(&[0; 4]);
    ftyp.extend_from_slice(b"mif1");
    [bx(b"ftyp", &ftyp), meta, bx(b"mdat", &[0; 64])].concat()
}

#[test]
fn the_primary_items_size_not_a_tiles() {
    assert_eq!(heif_size(&heic(b"heic", None)), PixelSize::new(4032, 3024));
    assert_eq!(heif_size(&heic(b"avif", None)), PixelSize::new(4032, 3024));
}

#[test]
fn a_quarter_rotation_turns_the_size() {
    assert_eq!(
        heif_size(&heic(b"heic", Some(1))),
        PixelSize::new(3024, 4032)
    );
    assert_eq!(
        heif_size(&heic(b"heic", Some(2))),
        PixelSize::new(4032, 3024)
    );
    assert_eq!(
        heif_size(&heic(b"heic", Some(3))),
        PixelSize::new(3024, 4032)
    );
}

#[test]
fn the_meta_box_is_enough_without_the_pixels() {
    let file = heic(b"heic", None);
    assert_eq!(
        heif_size(&file[..file.len() - 40]),
        PixelSize::new(4032, 3024)
    );
}

#[test]
fn other_iso_files_are_not_heif() {
    assert_eq!(heif_size(&heic(b"isom", None)), None);
    assert_eq!(heif_size(b"not a file"), None);
}
