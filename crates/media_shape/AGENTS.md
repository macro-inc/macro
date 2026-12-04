# media_shape

## What it is

Shared infrastructure for media attachments: the pixel size (and length) of
an image or video, read from its headers so a timeline can reserve the space
before the file loads. Used for channel message attachments and external
chat sends.

## Start here

- `src/image_size.rs`: image size with EXIF orientation applied, as browsers
  draw it.
- `src/mp4.rs`: ISO-BMFF box headers and the movie box's frame size and
  length.
- `src/heif.rs`: HEIF/AVIF (HEIC photos) primary image size from the `meta`
  box, rotation applied; `image_size` falls back to it.
- `src/matroska.rs`: Matroska/WebM first video track size from `Tracks`.

## Scope

- Owns: parsing sizes and lengths out of file bytes. Pure: no I/O.
- Not here: fetching the bytes → the caller's outbound adapter (for example
  `messages::outbound::static_media_sizes`, which reads ranges of a static
  file and walks top-level boxes with `mp4::box_header`).

## Boundaries

- Depends on: `image` (the workspace's formats; it has no HEIC/AVIF
  decoder, so `heif.rs` reads those boxes itself), `nom`.
- Used by: `messages`, `external_chat`.

## Checks

- `cargo test -p media_shape`

## Gotchas

- A size is `None` for a format this crate can't read (an `ftyp`-less
  file, a Matroska file whose tracks follow its media); callers keep the value
  unknown rather than guessing.
- `image_size` accepts the start of a file; a JPEG whose EXIF block is larger
  than the prefix needs a longer read.
