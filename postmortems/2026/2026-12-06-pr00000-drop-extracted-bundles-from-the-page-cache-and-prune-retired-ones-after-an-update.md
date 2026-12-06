---
pr: 00000
title: "fix(teammate-guest): drop extracted bundles from the page cache and prune retired ones after an update"
date: 2026-12-06
area: "teammates"
crates:
  - "teammates_admin"
paths:
  - "tooling/teammates_admin/src/guest/transaction.rs"
  - "tooling/teammates_admin/src/guest/transaction/archive.rs"
  - "tooling/teammates_admin/src/guest/transaction/bundles.rs"
  - "nix/macro-box/_agent.nix"
severity: internal
source: written
---

# fix(teammate-guest): drop extracted bundles from the page cache and prune retired ones after an update

[#00000](https://github.com/macro-inc/macro/pull/00000).

## Symptom

On a dev agent computer, the host saw the VM's memory grow by about 0.7 GB
with each applied runtime update until it was full. Inside the guest no
process grew: the guest daemon's cgroup held about 3 GB of file pages, and
the bundles directory held five retired runtimes beside the selected one.

## Root cause

The guest daemon downloads and extracts each runtime bundle, which leaves
the archive's and the extracted files' pages in the page cache, charged to
the daemon's cgroup. The VM's free page reporting returns only freed guest
pages to the host, so cached pages stay charged to the VM. The daemon
pruned retired bundles only at boot, and only when the agent's cgroup was
empty, so an update never freed the runtime it retired.

## Fix

After a bundle is extracted and sealed, the daemon deletes the archive and
syncs every extracted file and drops it from the page cache
(`POSIX_FADV_DONTNEED`). The prune runs at boot, before every runtime
transaction and after every update. It keeps the selection, a journaled
transaction's previous runtime, and any bundle a process in the agent's
cgroup still runs from (executable, working directory or a mapped file),
since the agent's unit restarts only its main process. The daemon's unit
gains `CAP_SYS_PTRACE` to read those processes' `/proc` entries.

## How it was found

Memory measurements on a dev agent computer across runtime updates,
compared with the guest's cgroup memory statistics and the bundles
directory.

## Prevention

Transaction tests that an applied update prunes a runtime no process uses,
keeps one a process in the agent's cgroup (or below it) runs from until it
exits, and that the cache drop covers every extracted file; a
`macro-box-guest` VM assertion that an applied update removes the retired
runtime.
