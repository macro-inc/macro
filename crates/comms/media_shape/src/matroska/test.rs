use super::*;

/// An element with a one-to-four byte id and an eight-byte size.
fn el(id: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes: Vec<u8> = id
        .to_be_bytes()
        .into_iter()
        .skip_while(|b| *b == 0)
        .collect();
    bytes.push(0x01);
    bytes.extend_from_slice(&(payload.len() as u64).to_be_bytes()[1..]);
    bytes.extend_from_slice(payload);
    bytes
}

/// An element of unknown size, as a live recording writes its segment.
fn open_el(id: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes: Vec<u8> = id.to_be_bytes().to_vec();
    bytes.push(0xFF);
    bytes.extend_from_slice(payload);
    bytes
}

fn uint_el(id: u32, value: u64) -> Vec<u8> {
    el(id, &value.to_be_bytes())
}

fn track(kind: u64, video: &[Vec<u8>]) -> Vec<u8> {
    el(
        TRACK_ENTRY,
        &[uint_el(TRACK_TYPE, kind), el(VIDEO, &video.concat())].concat(),
    )
}

fn webm(tracks: &[Vec<u8>], open: bool) -> Vec<u8> {
    let body = [
        el(0x1549_A966, b"info"),
        el(TRACKS, &tracks.concat()),
        el(CLUSTER, &[0; 32]),
    ]
    .concat();
    let segment = if open {
        open_el(SEGMENT, &body)
    } else {
        el(SEGMENT, &body)
    };
    [el(EBML, &el(0x4282, b"webm")), segment].concat()
}

#[test]
fn the_first_video_tracks_size() {
    let audio = track(2, &[]);
    let video = track(
        VIDEO_TRACK,
        &[uint_el(PIXEL_WIDTH, 1280), uint_el(PIXEL_HEIGHT, 720)],
    );
    for open in [false, true] {
        let file = webm(&[audio.clone(), video.clone()], open);
        assert!(is_matroska(&file));
        assert_eq!(matroska_size(&file), PixelSize::new(1280, 720), "{open}");
    }
}

#[test]
fn a_display_size_in_pixels_wins() {
    let video = track(
        VIDEO_TRACK,
        &[
            uint_el(PIXEL_WIDTH, 1440),
            uint_el(PIXEL_HEIGHT, 1080),
            uint_el(DISPLAY_WIDTH, 1920),
            uint_el(DISPLAY_HEIGHT, 1080),
        ],
    );
    assert_eq!(
        matroska_size(&webm(&[video], false)),
        PixelSize::new(1920, 1080)
    );
}

#[test]
fn media_before_the_tracks_is_unknown() {
    let file = [
        el(EBML, &[]),
        el(SEGMENT, &[el(CLUSTER, &[0; 8]), el(TRACKS, &[])].concat()),
    ]
    .concat();
    assert_eq!(matroska_size(&file), None);
    assert!(!is_matroska(b"\0\0\0\x18ftypisom"));
    assert_eq!(matroska_size(b"\x1a\x45\xdf"), None);
}
