# media_shape

Reads an image or video's pixel size (and length) from its headers, so a
timeline can reserve space before the file loads: channel message attachments
and external chat sends. Pure, no I/O: callers fetch the bytes (for example
`messages_outbound::static_media_sizes`). The `image` crate has no HEIC/AVIF
decoder, so `heif.rs` reads those boxes itself. Check: `just rust-test -p media_shape`.

- A size is `None` for a format this crate can't read (an `ftyp`-less file, a
  Matroska file whose tracks follow its media); callers keep it unknown rather
  than guessing.
- `image_size` applies EXIF orientation as browsers draw it and accepts the
  start of a file; a JPEG whose EXIF block is larger than the prefix needs a
  longer read.
