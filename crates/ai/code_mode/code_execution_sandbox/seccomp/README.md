# Vendored seccomp profile

`docker-default.json` is Docker's default seccomp profile, unchanged:

- Source: https://github.com/moby/profiles/blob/9ee3204f0d0cfa19ca2c6a7b0fcf5a2b353954ae/seccomp/default.json
- Commit: `9ee3204f0d0cfa19ca2c6a7b0fcf5a2b353954ae` (2026-11-10)
- SHA-256: `3320527d4568265ac97a077609b1bfd4cfd0d789eeb9239b7e094b1526675406`

`src/seccomp.rs` evaluates it for a process with no capabilities on the native
architecture and adds its tighten-only list (`TIGHTEN`); nothing here is
hand-written policy. To update: download the file at a newer commit, replace
this one, update the commit, date and hash here and in
`DOCKER_DEFAULT_SHA256`, and run the crate's tests (the probe test checks the
compiled filter still refuses namespaces, ptrace, mount, io_uring, keyctl and
bpf).
