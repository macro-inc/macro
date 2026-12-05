# kafka_util

Shared environment-aware Kafka producer and consumer transports for backend adapters.

The crate centralizes plaintext-local versus MSK-IAM construction, provides a delivery-confirmed event producer, and exposes two type-safe consumption modes:

- Named consumer groups implement `GroupName` and may subscribe, pause, receive, and mark records handled (`mark_handled`, `mark_position`; the client commits the marks about once a second, on revocation and on close, and at once at a partition's first mark since it was assigned), and declare where new partitions start (`INITIAL_OFFSET`) and how far ahead of the application they fetch (`PREFETCH`).
- `Ungrouped` consumers use manual partition assignment and may pause and receive, but cannot subscribe, mark or commit.

Ungrouped consumers assign every current partition at an explicit earliest or latest offset. Application adapters remain responsible for domain mapping, decoding, retries, poison-message handling, and refreshing assignments if topic partition counts change.

## Marks

A grouped consumer marks each record it handled (`mark_handled`), which stores
an in-memory offset; the client commits the marks every second, on revocation,
and when the consumer is dropped, and at once, asynchronously, at a partition's
first mark since it was assigned (`commit_first_mark`, which commits the
client's marks, never a given offset). Never commit each record: an asynchronous
commit per record queues one request each while the consumer reads faster than
the broker acknowledges, as it does behind a backlog. Draining a million records
that way held 1.27 GiB in a local test, against 15 MiB marking. The one
exception is a consumer whose replay starts work it can't deduplicate, such as
the agent harness's commands and the agent trigger consumers: it commits each
record synchronously (`commit_handled`).

- A dropped grouped consumer closes: it commits its marks and leaves the group,
  blocking the thread until done. Drop it before the process exits. A member
  killed without closing replays about a second of handled records, more while
  the group rebalances or its coordinator isn't answering commits. On a
  partition with no committed offset yet, a `Latest` group resumes at the
  partition's end instead: a member killed, losing the partition or stopping
  before its first mark there is committed skips what it received. Committing
  that mark at once shortens the window, which stays open until a commit for
  that partition succeeds: usually one round trip. A partition's first-mark
  commit is tried once per assignment: if the broker refuses it, later marks
  there wait for the next commit, the timer's or another partition's first-mark
  commit (each commits every partition's marks).
- No caller sees a timer, first-mark, revocation or close commit. `StatisticsContext` logs
  one the broker refuses ("Kafka refused a commit of marked records"), naming
  up to ten refused partitions. A close commit's result can go unlogged:
  rust-rdkafka stops serving callbacks once the client says it closed.
- A consumer that keeps its own record of what it marked, or of records still in
  flight, forgets a partition's once `take_revoked` names it (call it after each
  receive): the client forgets its marks for a lost partition, and the partition
  comes back at the group's committed offset, which another member may have
  moved. A refused mark (`mark_handled` or `mark_position` returns false) is not
  enough: a partition can be lost and come back with no mark attempted in
  between.
- Mark each partition's records in received order. A mark below the group's
  committed offset can be committed, moving the group back (for one from state
  kept across a lost and regained partition), and closing hung in tests after a
  mark moved back below an earlier one.
- A consumer that finishes records out of order tracks them itself and marks a
  partition's next offset (`mark_position`), as the search processing service's
  offset ledger does.
- Read-ahead is bounded by default (`Prefetch::DEFAULT`); a group opts out with
  `Prefetch::Unbounded` only after measuring it needs the throughput.
- The mock broker refuses commits while a group rebalances (real Kafka accepts
  them), so prove commits on revocation against a real broker.
