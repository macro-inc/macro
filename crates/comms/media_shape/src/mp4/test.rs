use super::*;

fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(kind);
    bytes.extend_from_slice(payload);
    bytes
}

/// A version-0 movie header: `duration` units at `timescale` per second.
fn mvhd_box(timescale: u32, duration: u32) -> Vec<u8> {
    let mut payload = vec![0; 4 + 8];
    payload.extend_from_slice(&timescale.to_be_bytes());
    payload.extend_from_slice(&duration.to_be_bytes());
    payload.extend_from_slice(&[0; 80]);
    mp4_box(b"mvhd", &payload)
}

/// A version-0 track header with the given rotation matrix start and size.
fn tkhd_box(a: i32, b: i32, width: u32, height: u32) -> Vec<u8> {
    let mut payload = vec![0; 4 + 20 + 16];
    payload.extend_from_slice(&a.to_be_bytes());
    payload.extend_from_slice(&b.to_be_bytes());
    payload.extend_from_slice(&[0; 28]);
    payload.extend_from_slice(&(width << 16).to_be_bytes());
    payload.extend_from_slice(&(height << 16).to_be_bytes());
    mp4_box(b"tkhd", &payload)
}

fn moov(tracks: &[Vec<u8>]) -> Vec<u8> {
    let mut moov = mvhd_box(600, 7500);
    for track in tracks {
        moov.extend(mp4_box(b"trak", track));
    }
    mp4_box(b"moov", &moov)
}

/// The media data first, as many encoders write it.
fn mp4(tracks: &[Vec<u8>]) -> Vec<u8> {
    let mut file = mp4_box(b"ftyp", b"isom\0\0\0\0");
    file.extend(mp4_box(b"mdat", &[7; 64]));
    file.extend(moov(tracks));
    file
}

#[test]
fn a_video_has_its_track_size_and_length() {
    let audio = tkhd_box(1 << 16, 0, 0, 0);
    let video = tkhd_box(1 << 16, 0, 1920, 1080);
    assert_eq!(
        movie(&mp4(&[audio, video])),
        Movie {
            size: PixelSize::new(1920, 1080),
            seconds: Some(13),
        }
    );
}

#[test]
fn a_portrait_video_is_measured_as_shown() {
    let turned = tkhd_box(0, 1 << 16, 1920, 1080);
    assert_eq!(movie(&mp4(&[turned])).size, PixelSize::new(1080, 1920));
}

#[test]
fn the_movie_box_alone_is_enough() {
    let file = moov(&[tkhd_box(1 << 16, 0, 640, 360)]);
    let header = box_header(&file).unwrap();
    assert!(header.is_movie());
    assert_eq!(header.extent, BoxExtent::Bytes(file.len() as u64));
    let payload = &file[usize::from(header.header_len)..];
    assert_eq!(moov_movie(payload).size, PixelSize::new(640, 360));
}

#[test]
fn box_headers_say_how_far_each_box_runs() {
    let mut large = 1u32.to_be_bytes().to_vec();
    large.extend_from_slice(b"mdat");
    large.extend_from_slice(&(5_000_000_000u64).to_be_bytes());
    assert_eq!(
        box_header(&large),
        Some(BoxHeader {
            kind: *b"mdat",
            header_len: 16,
            extent: BoxExtent::Bytes(5_000_000_000),
        })
    );
    let mut to_end = 0u32.to_be_bytes().to_vec();
    to_end.extend_from_slice(b"mdat");
    assert_eq!(
        box_header(&to_end).map(|h| h.extent),
        Some(BoxExtent::ToEnd)
    );
    // Shorter than its own header.
    let mut short = 4u32.to_be_bytes().to_vec();
    short.extend_from_slice(b"free");
    assert_eq!(box_header(&short), None);
    assert_eq!(box_header(b"\0\0"), None);
}

#[test]
fn unreadable_files_have_no_movie() {
    assert_eq!(movie(b"not really a file"), Movie::default());
    // A movie box cut short.
    let file = mp4(&[tkhd_box(1 << 16, 0, 640, 360)]);
    assert_eq!(movie(&file[..file.len() - 4]), Movie::default());
}
