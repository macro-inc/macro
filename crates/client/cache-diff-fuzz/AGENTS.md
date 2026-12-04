# cache-diff-fuzz

## What it is

A differential fuzzer for the client GraphQL cache. Two builds of it, one per
version of the cache (before and after a change), run the same seeded operation
sequences through the native host engine. Every response and every table left on
disk after a reopen must come out the same, apart from the lock timings a queued
mutation's answers report and what a mode below masks on purpose (it says what).

## How it works

- `build.rs` copies the Tauri host's `engine` module
  (`apps/web/tauri/graphql_cache_plugin/src/engine*`) into the binary, so the
  fuzzer drives the same `EngineHandle` the desktop app does. `src/fuzz_hooks.rs`
  is compiled inside that module.
- `src/sequence.rs` generates a case from a seed: hydrates, writes, reads, Soup
  filters and live views of them (read, read since, resume, release), search, the optimistic mutation queue (enqueue, claim, commit,
  rollback, defer), deletes, invalidation, people search, people reference resolution (it reads
  every cached contact, unless it answers that people context is pending), idle, reopen, crash,
  probes, and written pages again with one value broken (`src/malformed.rs`). Responses come from `src/faker.rs` over the app schema.
  Random filters rarely fill a first candidate window (64 candidates), so a `deep-window`
  op hydrates every core page and filters for a few documents past the first window: the
  window has to extend past the rows it rejects. It invalidates nothing, since any incomplete
  document in a query's partitions answers it as incomplete before a window runs.
  An `id-list` op filters a channel, document or chat partition on 2 to 500 ids (some uncached,
  sometimes one twice) as a balanced `or`, as the channel list does: storage reads a short
  list from its keys instead of a window, and both must agree.
  Mail filters often use the app's mail tabs (`assets/mail-tabs.json`), and some of those
  with the tab's tree reshaped: `not(not(tree))`, or joined by `or` or `and` to a random tree or,
  half the time, to one literal the cache compiles (read, inbox visibility, thread, owner). A
  tab's `shared` literal joined to its tree by `and` stays at the top, the only place the cache
  compiles it, and a tree that is only a `shared` literal is not reshaped.
- `src/exec.rs` runs a case. `src/normalize.rs` replaces the ids the engine mints
  (`#1`, `#2`, …), keeps every id that appears in the case, and drops the
  lock timings (`engine`) a queued mutation's enqueue and commit answers report. `src/dump.rs`
  writes the tables after a final reopen, each value tagged with its type.
- A reset on open (`open_or_reset` deleting a file it can't read) and a failed
  checkpoint at an `idle` op's hook are recorded, not hidden: the first goes into the
  trace, the second stops the run. A checkpoint the host's own idle task runs
  (`--no-idle-hook`) is not observed; only its effect on what is read and stored is. A run that stops early writes `abort` to its trace and
  exits non-zero, so `fuzz.sh` counts the seed as failed.

## Recipes

- Build a side: `build-side.sh NAME BASE [BRANCH...]`, NAME of letters, digits, `-` and `_` (a detached worktree in
  `~/.cache/cache-diff-fuzz/sides/NAME`, binary in `bin/NAME`). Set
  `IDLE_CHECKPOINT=1` when the side has `TursoStorage::checkpoint_if_due`: it turns on the
  fuzzer's `idle` op checkpoint. A native host with its own background idle checkpoint runs
  that on every side, whatever the flag.
- Compare: `fuzz.sh RUN FIRST COUNT SIDE_A SIDE_B [JOBS]`. RUN must be a new name
  of the same characters as NAME (so must `TARGET`).
  The run works on copies of both binaries, the schema and the assets, so a
  rebuild or an edit meanwhile does not reach it. Differences go to `runs/RUN/diffs.txt`, seeds a side could not finish to
  `runs/RUN/failures.txt`; it exits 0 only when neither has a line.
- Shrink a difference: `minimize.sh SEED SIDE_A SIDE_B`. It reruns the case from an
  empty file, so it can't shrink a finding of an `UPGRADE` or `CHAIN_*` run: rerun
  those from the file kept in `runs/RUN/upgrade/SEED` by hand.
- When a change alters how records are encoded on purpose, compare with
  `FUZZ_ARGS=--decoded-records`: `records.value` is compared as the record each
  side's own codec decodes, and a `search_documents.source_hash` equal to the hash
  of its record's stored bytes as `h:record`. Response `sourceHash` values become
  `h1`, `h2`, … by first appearance. Every other byte is still compared.
- When a change moves index document facts into another table (storage schema 13 keeps
  them as one blob per document), add `--decoded-facts`: `index_document_facts` is
  compared as each complete document's facts, decoded from the blob or gathered from
  the fact tables, and `meta`'s storage schema version is masked.
- When a change moves the search index into slots (storage schema 14's `search_slots` and
  `search_rows`, a bucket per row id range), add `--decoded-search` with `--decoded-facts`
  (which masks the schema version): those tables are written as `search_documents` rows
  (profile, type, id, bucket, text, time, hash), without slot numbers or row ids. A row
  whose slot is missing, belongs to another profile, or doesn't hold its row id shows in its
  bucket, and a bucket with more than one slot in `search_slots_shared`. `--ignore-rows`
  filters the stored tables before this, so don't give it `bucket` or `profile` here.
- When the host checkpoints on its own once quiet (an idle task 100 ms after its last
  command), add `--real-pause 95` to `FUZZ_ARGS`: `idle`, `reopen` and `crash` ops
  first wait that long plus up to 30 ms in real time, so the host's copy runs, and the
  reopen or crash after a pause can land while it copies. `--no-idle-hook` stops
  `idle` ops calling the host's idle point, so only the host's own task checkpoints.
  Stats count `pause.database-written`: pauses during which a copy reached the
  database file. Background tasks the host spawns run on a Tokio runtime.
- When the storage writes an older cache's Mail attachment facts in batches after the
  open (`TursoStorage::write_attachment_facts`, `cfg(attachment_batches)`), the fuzzer
  writes all of them before the first op after each open, so a side answers as one that
  wrote them in the open did. `--attachment-batches-per-op` writes one batch before
  each op instead, as an idle host between commands does, and the rest after the last
  op, so the stored rows of both ways compare: until the last batch, attachment filters
  answer `unsupported`, which differs from a side that has them by design.
  Stats count `attachment-facts.batch`.
- When the cache core splits a hydrate into a stage and a commit (`Engine::stage_hydrate`),
  build the side with `STAGED_HYDRATE=1` and give it `--stage-hydrates`: each hydrate is
  staged before the op ahead of it runs and committed at its own turn, or, when that op made
  the stage stale, sent through the host's `hydrate_query` instead (stats `stage.committed`,
  `stage.whole-at-commit`; a native host that stages hydrates itself stages that one again).
  A stage that fails answers the hydrate with its error, as the browser's `prepareHydrate`
  rejects, unless storage moved since it was staged; then it goes through `hydrate_query` too.
  Staging reads the authority and the contact fence before the op ahead, which the
  browser never lets a write do; a difference that only that ordering explains is the
  harness's.
- When the cache core also stages a query write (`Engine::stage_write`), a side built with
  `STAGED_HYDRATE=1` takes `--stage-writes`: each query write is normalized, its projections
  read and its write computed before the op ahead of it runs, as the browser's `prepareWrite`
  and `stageWrite` do, then committed at its own turn, or run whole through the host's
  `write` when that op made the stage stale (stats `stage-write.committed`,
  `stage-write.whole-at-commit`). A stage that fails answers the write with its error unless
  storage moved since. A committed stage settles the host's commit log as every record.
  Unlike hydrate staging, it reads no authority ahead of the op before, as the browser's
  prepare doesn't. A write is not staged ahead of a teardown or of a read registering the
  operation it registers (`stage-write.held.*`): the engine worker runs neither between a
  write's slices, and a teardown there would leave the write registering an operation
  already gone.
- When reads may run while a hydrate writes, add `--concurrent-reads RATE` (0 to 1) to
  both sides: that share of hydrates runs with reads from other threads. A read issued
  before the hydrate returned must equal the state before it or after it, and one issued
  after it returned the state after it, or the seed fails. Timers don't guarantee overlap:
  stats `split.issued-during` and `split.issued-after` say how many reads overlapped.
- When a change stores new rows on purpose, such as a derived sort fact and the `meta`
  key that versions it, add `--ignore-rows COLUMN=VALUE` (repeatable: e.g.
  `attribute=NAME`, `key=NAME`) to both sides: every table declaring that column leaves
  out the rows holding that text (and `--decoded-facts` the blob facts of that attribute).
  Optimistic layers keep the projections they apply as JSON text, so add
  `--ignore-json-fact NAME` too: in each layer's `projectionMutations` it drops NAME from a
  `Patch`'s `sorts` and `exact` and a `Replace`'s `sort_facts` and `exact_facts`, and from an `Unknown`'s `affected_attributes` that names another
  attribute (an empty list means every attribute); layer text is then compared re-serialized. In a `CHAIN_*` run comparing a migrated file with a
  fresh one, segment 0 is old against new and differs by design; compare the last
  segments' traces, which end with a hash per table (`runs/RUN/upgrade/SEED/{a,b}1`, kept
  for each differing seed; rerun the segment with `--full` for the rows).
- When a change touches the predicate index's limit of 256 distinct attributes per
  document, add `--wide-properties SHARE` to both sides: that share of email threads in
  responses (chosen by id) get 237 to 243 properties, each of its own definition, so their
  attributes land around the limit. Every copy of a wide thread carries the same properties,
  so a copy at another revision (which can move it in or out of the Inbox, or change its
  account or read state) never changes its property attributes. It changes the cases
  generated; without it no extra draw is made.
- When a change touches what happens when a storage write fails (records taken out of the hot
  tier until the write commits, say), build both sides with `STORAGE_FAULTS=1` and give both
  `--fail-writes SHARE`: that share of ops runs with the next record put armed to fail as a
  database error does (build-side.sh patches a flag into cache-turso's test fault point, after
  the first record a write transaction puts; settling an optimistic mutation writes through
  another point and is not failed). `--fail-reads SHARE` does the same for the next
  `get_batch` of records from storage, and refuses `--concurrent-reads` and `--abandon-reads`,
  whose reads on other threads could take it. A write on another thread (one resuming work a
  `--start-from` file left) can still take a write fault.
  `minimize.sh` replays the case under seed 0 and shifts op indexes, so it doesn't keep the
  fault schedule: shrink a fault finding by hand. The ops are picked from the seed apart from
  the case, so the cases don't change. A side that skips a write or read the other makes can
  fail where the other doesn't; check that before calling it a regression. Stats count
  `fault.write.armed`, `fault.write.fired` and the same for `read`.
- `FUZZ_ARGS` goes to both sides; `FUZZ_ARGS_A` and `FUZZ_ARGS_B` to one each, for
  one build under two settings (e.g. `FUZZ_ARGS_B="--hot-capacity 16"` against
  itself: the hot tier is a cache, so its size must change nothing).
- Upgrade: `UPGRADE=1 fuzz.sh RUN FIRST COUNT OLD NEW`. OLD runs each case and keeps
  its file; both sides then start from that file (`--start-from`, which must lie outside
  `--work`) with a probe and
  the case again, so NEW must read and extend what OLD stored exactly as OLD does.
  Seeds that differ or fail keep the file in `runs/RUN/upgrade/SEED`. When NEW hashes
  records differently, add `--mask-source-hashes` to `FUZZ_ARGS`: NEW rehashes
  records OLD stored when the case writes them again, though their content is the same.
  `UPGRADE_FROM=OLDER` has a third side write the file instead, so two builds (a change and
  its base, or a mutant and its tip) both upgrade the same older build's file: what runs only
  on such an open, like deriving a new sort fact in place, is compared too. The writer gets
  `FUZZ_ARGS` but not `FUZZ_ARGS_A`, so `FUZZ_ARGS` may hold only options the older build has.
- Downgrade and mixed builds: `CHAIN_A="a a" CHAIN_B="b a" fuzz.sh RUN FIRST COUNT OLD NEW`.
  Each side runs a chain of builds on one file (`a` is SIDE_A, `b` SIDE_B): the first
  runs the case on an empty file, each next one starts from what the one before left,
  with a probe and the case again. `"b a"` against `"a a"` is NEW's file opened by OLD,
  compared with OLD alone; `"b a b a"` alternates builds across reopens. Add
  `--mask-source-hashes` when the builds hash records differently.
- A migrated file against a fresh one: `CHAIN_A="b b" CHAIN_B="a b"` with SIDE_A the older
  build and SIDE_B the newer: side a is NEW from an empty file, side b is OLD's file migrated
  by NEW, each then running the case again. Every segment is compared, so add
  `FUZZ_ARGS=--decoded-facts` when the builds' storage schema versions differ: it masks the
  version `meta` holds. A chain's stats are its segments' counters summed.
- Interrupted migration: build NEW with `MIGRATION_HOOKS=1` (its `cache-turso` needs the
  `migration-test-hooks` feature) and give it `FUZZ_ARGS_B="--interrupt-migration-after K"`
  (K from 1): its first open fails right after committing step K, as a killed process would
  (the hook must report it stopped that open), and the open after it finishes the migration.
  An open the hook did not stop is used as the engine's open. Stats count
  `migration.interrupted` (only opens that had that step to run are interrupted, so count
  them before trusting a clean run).
- Abandoned reads: add `--abandon-reads SHARE` to both sides. A side whose host has
  `EngineHandle::abandonable` sends that share of reads, filters, searches and keyed reads
  with a request id, abandons some while they queue on the held engine, and before writes
  and hydrates sends and abandons re-reads of operations the case registered; the other
  side runs every read (`src/exec/abandon.rs`). Abandoned answers are masked, an abandoned
  read that answered fails the seed, and operations left registered broadly drop out of
  `affectedOps`, where b must report every one a reported (`<seed>.broad`). Put the side
  without abandons as SIDE_A. `CHAIN_*` runs don't make that check. A `Dup` plan sends a
  second read with the same id; which of the two gets the engine first is up to the
  scheduler, so its operation stays masked either way, even when the second read's
  registration replaced the abandoned one's.
- Rerun one seed: `bin/SIDE --seed N --schema static_assets/schema.graphql --assets
  crates/client/cache-diff-fuzz/assets --out D --work D/w --full`. Use
  `--emit-case` and `--case FILE` to save a case and rerun it. A seed's case
  depends on the fuzzer source (hashed in `bin/SIDE.side`), the schema and the
  assets (hashed in `runs/RUN/run.txt`); rerun it with all three unchanged.

## Checks

- `cargo clippy -p cache-diff-fuzz --all-targets`
- After a generator change: a side compared with itself (`fuzz.sh self-X 1 50 X X`)
  reports 0 differences.

## Gotchas

- Both sides must be built from the same fuzzer source: `fuzz.sh` refuses
  otherwise. Use `FUZZER_SRC=<snapshot>` to build later sides from the same copy.
- Any change to `src/sequence.rs` or `src/sequence/` changes every seed's case. Earlier runs can't be
  rerun by seed number after that.
- A crash copies the cache files and abandons the engine, so it can't model a
  lost fsync.
- The browser build (OPFS, the SharedWorker coordinator, the wasm shell's hydrate
  split) is not reached here.
