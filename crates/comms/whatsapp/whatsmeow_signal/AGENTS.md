# whatsmeow_signal

The Signal protocol for WhatsApp linked devices: `Libsignal` implements the
whatsmeow port's `signal::{CurveSignatures, SignalProtocol}` traits
(`crates/comms/whatsapp/whatsmeow/src/signal.rs`); `libsignal()` returns the
`Arc<dyn whatsmeow::Signal>` a `Client` takes. AGPL-3.0-only.

- XEdDSA and Curve25519: `libsignal-core`, unmodified, tag `v0.105.2` (pinned in
  the root `Cargo.toml`).
- X3DH, Double Ratchet and sender keys: libsignal's `rust/protocol` vendored
  from `v0.74.1` into `src/protocol/` and patched (`NOTICE` and file headers
  list the changes). Official libsignal can't be the dependency: since v0.75 it
  rejects bundles and pre-key messages without Kyber (WhatsApp has none); it
  writes version-3 messages with byte `0x34`, which whatsmeow's MAC check
  rejects ("no valid sessions"; it recomputes over `0x33`); and its sender key
  wire format is not WhatsApp's.
- Records are libsignal's `RecordStructure` and `SenderKeyRecordStructure`
  protobufs (`proto/storage.proto`); Go whatsmeow stores keep JSON, so a Go
  database can't be imported as is.

## Checks

- `just rust-test -p whatsmeow_signal` replays `testdata/interop_transcript.json`.
- After touching `src/protocol/`, also run the live Go test
  (`testdata/generator/README.md`).

## Gotchas

- Don't upgrade the vendored modules wholesale: newer code assumes Kyber and
  SPQR. Port fixes by hand and record them in `NOTICE`.
- Never log or put in errors a `SignalAddress`: its name is a phone number or
  LID.
- `seeded` constructors exist only under `cfg(test)`; production randomness is
  `StdRng::from_os_rng` per call. The transcript replay pins output for its
  seeds, so a `rand` upgrade can require re-recording.
- `tests/client_end_to_end.rs` runs a real `Client` against
  `whatsapp_fake_server` through a dev-dependency cycle; it must stay an
  integration test so both sides share one crate instance.
- Do not take code from whatsapp-rust, wa-agent, libsignal-node or
  go.mau.fi/libsignal (GPL); the Go oracle only calls it.
