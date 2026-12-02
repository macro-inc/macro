use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const FILE_ID: Uuid = Uuid::from_u128(7);

/// The distribution: serves byte ranges of one file and counts what it sent.
#[derive(Clone)]
struct Ranges {
    file: Arc<Vec<u8>>,
    sent: Arc<AtomicUsize>,
    whole_reads: Arc<Mutex<u8>>,
}

impl Ranges {
    fn new(file: Vec<u8>) -> Self {
        Self {
            file: Arc::new(file),
            sent: Arc::default(),
            whole_reads: Arc::default(),
        }
    }
}

impl Respond for Ranges {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let len = self.file.len();
        let Some(range) = request
            .headers
            .get("range")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("bytes="))
            .and_then(|value| value.split_once('-'))
            .and_then(|(start, end)| {
                Some((start.parse::<usize>().ok()?, end.parse::<usize>().ok()?))
            })
        else {
            *self.whole_reads.lock().unwrap() += 1;
            self.sent.fetch_add(len, Ordering::SeqCst);
            return ResponseTemplate::new(200).set_body_bytes(self.file.as_slice());
        };
        let (start, end) = range;
        if start >= len {
            return ResponseTemplate::new(416)
                .insert_header("content-range", format!("bytes */{len}"));
        }
        let end = end.min(len - 1);
        self.sent.fetch_add(end + 1 - start, Ordering::SeqCst);
        ResponseTemplate::new(206)
            .insert_header("content-range", format!("bytes {start}-{end}/{len}"))
            .set_body_bytes(&self.file[start..=end])
    }
}

async fn serve(file: Vec<u8>) -> (MockServer, Ranges, StaticFileMediaSizes) {
    let server = MockServer::start().await;
    let ranges = Ranges::new(file);
    Mock::given(method("GET"))
        .and(path(format!("/file/{FILE_ID}")))
        .respond_with(ranges.clone())
        .mount(&server)
        .await;
    let sizes = StaticFileMediaSizes::new(StaticFileServiceClient::new("key".into(), server.uri()));
    (server, ranges, sizes)
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(width, height)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = u32::try_from(payload.len() + 8)
        .unwrap()
        .to_be_bytes()
        .to_vec();
    bytes.extend_from_slice(kind);
    bytes.extend_from_slice(payload);
    bytes
}

fn moov(width: u32, height: u32) -> Vec<u8> {
    let mut mvhd = vec![0; 12];
    mvhd.extend_from_slice(&1000u32.to_be_bytes());
    mvhd.extend_from_slice(&4000u32.to_be_bytes());
    let mut tkhd = vec![0; 4 + 20 + 16];
    for value in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        tkhd.extend_from_slice(&value.to_be_bytes());
    }
    tkhd.extend_from_slice(&(width << 16).to_be_bytes());
    tkhd.extend_from_slice(&(height << 16).to_be_bytes());
    let trak = mp4_box(b"trak", &mp4_box(b"tkhd", &tkhd));
    mp4_box(b"moov", &[mp4_box(b"mvhd", &mvhd), trak].concat())
}

/// A camera file: the movie box after a large media data box.
fn camera_mp4(width: u32, height: u32, media_len: usize) -> Vec<u8> {
    [
        mp4_box(b"ftyp", b"isom\0\0\0\0isom"),
        mp4_box(b"mdat", &vec![0; media_len]),
        moov(width, height),
    ]
    .concat()
}

#[tokio::test]
async fn an_image_is_measured_from_its_first_bytes() {
    let (_server, ranges, sizes) = serve(png(1200, 900)).await;
    let size = sizes.size(StaticMediaKind::Image, FILE_ID).await.unwrap();
    assert_eq!(
        size,
        Some(StaticMediaSize {
            width: 1200,
            height: 900
        })
    );
    assert_eq!(*ranges.whole_reads.lock().unwrap(), 0);
}

#[tokio::test]
async fn a_video_with_its_movie_box_last_is_measured_without_reading_its_media() {
    let media_len = 4 * 1024 * 1024;
    let (_server, ranges, sizes) = serve(camera_mp4(1920, 1080, media_len)).await;
    let size = sizes.size(StaticMediaKind::Video, FILE_ID).await.unwrap();
    assert_eq!(
        size,
        Some(StaticMediaSize {
            width: 1920,
            height: 1080
        })
    );
    assert_eq!(*ranges.whole_reads.lock().unwrap(), 0);
    assert!(ranges.sent.load(Ordering::SeqCst) < 3 * BOX_CHUNK as usize);
}

#[tokio::test]
async fn a_video_with_its_movie_box_first_is_measured_in_one_read() {
    let file = [
        mp4_box(b"ftyp", b"isom\0\0\0\0isom"),
        moov(720, 1280),
        mp4_box(b"mdat", &vec![0; 1024 * 1024]),
    ]
    .concat();
    let (server, _ranges, sizes) = serve(file).await;
    let size = sizes.size(StaticMediaKind::Video, FILE_ID).await.unwrap();
    assert_eq!(
        size,
        Some(StaticMediaSize {
            width: 720,
            height: 1280
        })
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_file_with_no_size_in_its_headers_is_unknown() {
    let (_server, _ranges, sizes) = serve(b"not a picture or a movie".to_vec()).await;
    assert_eq!(
        sizes.size(StaticMediaKind::Image, FILE_ID).await.unwrap(),
        None
    );
    assert_eq!(
        sizes.size(StaticMediaKind::Video, FILE_ID).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn a_missing_file_is_an_error() {
    let server = MockServer::start().await;
    let sizes = StaticFileMediaSizes::new(StaticFileServiceClient::new("key".into(), server.uri()));
    assert!(sizes.size(StaticMediaKind::Image, FILE_ID).await.is_err());
}
