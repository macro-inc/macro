# call_recording_preview_handler

S3-triggered Lambda that writes a `PREVIEW.jpg` thumbnail (a midpoint frame) for each
uploaded call recording (`calls/.../*.mp4`) with ffmpeg/ffprobe. `src/key.rs`
(`KeyDecision`/`SkipReason`) decides which keys count as a call recording; `src/ffmpeg.rs`
wraps the subprocesses with a timeout and a frame-extraction fallback.

## Checks

- `just rust-test -p call_recording_preview_handler`
- `just build` bundles static ffmpeg/ffprobe into the Lambda zip
  (`scripts/package-ffmpeg.sh`). They aren't a Cargo dependency, so `cargo build` alone
  makes no deployable zip.
