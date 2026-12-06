# Computer overcommit

Each Firecracker host runs more computers than its hardware holds at once:
allocation ratios let awake computers' vCPUs and memory exceed the host's,
and live memory limits keep what they actually use in check; a storage pool
ceiling keeps purchases off a host whose disks are filling. Every setting is
a column of the host's `hosted_runtime_host` row, so tuning a host is an
`UPDATE`, never a deploy. How it works: the **Overcommit** and **Relief and
wakes** entries of [Macro computers](../architecture/macro-computers.md);
rollout order: [Firecracker computers rollout](../architecture/firecracker-computers-rollout.md).

## Settings

Defaults were measured on an n2-standard-32 (32 vCPUs, 128 GiB) restoring
4 vCPU / 8 GiB computers from one golden snapshot; every new host row gets
them.

| Column | Default | Why |
| --- | --- | --- |
| `cpu_allocation_percent` | 600 | 6:1 awake vCPUs. Idle computers cost ~0.04 cores each and bursty neighbours leave an active computer's latency unchanged. With every vCPU busy a computer runs ~9.5× slower at 6:1, but ~2.8× when the host agent gives active computers more `cpu.weight`, which it does. |
| `ram_allocation_percent` | 400 | 4:1 awake memory past the reserve. Measured resident: ~0.65 GiB idle, ~2.5 GiB lightly active; the live watermarks are the real guard, this only keeps admission sane. |
| `reserved_vcpus` | 2 | The host agent, restores (CPU-heavy on nested hosts) and kernel threads. |
| `reserved_memory_gib` | 16 | Kernel, agent, the golden snapshot's page cache and per-VM KVM overhead (~10 MiB each). |
| `oversell_factor` | 2 | Computers sold per awake one: hibernated and stopped computers hold no memory. |
| `memory_low_watermark_percent` | 70 | Relief stops below it; the host agent squeezes idle computers into zram above it. |
| `memory_high_watermark_percent` | 80 | At or above it the host admits no start or wake, and relief hibernates the idlest computers. |
| `memory_hard_ceiling_percent` | 90 | No start may take resident memory past it, and the host agent caps all guests' memory there (`memory.max` of the VMs' cgroup). |
| `start_resident_memory_mib` | 1536 | What a restored computer adds before it is measured. An enrolled computer that never ran a session holds ~0.83-0.97 GiB (base ~743 MiB, the agent adapter macrod starts at connect 88 MiB, the warm MCP spare 0-140 MiB); after a session ~1.35 GiB (the live Claude CLI kept between turns 265 MiB and the MCP server in use 108 MiB). |
| `minimum_idle_seconds` | 900 | Computers active in the last 15 minutes are never hibernated. |
| `memory_report_freshness_seconds` | 30 | A host whose report is older admits nothing (reports arrive every 10 s). |
| `max_concurrent_starts` | 1 | Fleet effects (creates, starts) and wakes at once on the host. Measured best is 8: a bounded queue restores a burst faster than running it all at once. |
| `pool_ceiling_percent` | 85 | No purchase is placed on the host while its storage pool is used above this share (at it still places). ZFS slows sharply as a pool nears full, and guest writes fail when it is; the margin is for the computers already there to grow. |

Resident memory is the host's `MemTotal - MemAvailable`, guests and host
together, as the host agent reports it.

## What happens as the storage pool fills

The host agent reads its pool every 10 s (the dataset tree's `zfs list`
used and available; on hosts without ZFS, the durable directory's
filesystem), and the overcommit pass stores the reading on the host row
(`pool_used_bytes`, `pool_total_bytes`, `pool_measured_at`) beside the
memory report. Only placing a new purchase looks at it; the host's computers
keep running, starting and waking.

| Pool reading | Effect |
| --- | --- |
| At or under the ceiling | Purchases are placed as capacity allows. |
| Above the ceiling | Purchases go to another host (`computer.overcommit.refusals{reason:pool_ceiling}`); with none left the offer shows Sold out. |
| Older than `memory_report_freshness_seconds` | Purchases go elsewhere (`stale_pool_report`): the agent stopped reading the pool or the pass stopped storing it. |
| None (`pool_*` null) | Not measured: the agent predates the reading, or never read the pool. Placement goes ahead as it did before hosts measured pools. |

## What happens as memory fills

| Resident memory | Effect |
| --- | --- |
| Under the low watermark | Everything admitted that fits the allocation ratios. |
| Low to high | Still admitting; the host agent squeezes computers idle for 30+ minutes into zram. |
| At or above high | No starts or wakes (`computer.overcommit.refusals{reason:high_watermark}`); computers wait with the normal capacity backoff. The overcommit pass hibernates the idlest computers (idle 15+ minutes, no agent turn running or queued) until under the low watermark. |
| Near the hard ceiling | A start that would cross it is refused (`hard_ceiling`). The cgroup limit is a backstop only: at it the kernel kills a VM by size, not idleness. |
| No report for 30 s | Nothing admitted (`stale_memory_report`): the host agent or the pass is down. |

A hibernated computer stays on to its team and wakes when they power it on or
a prompt arrives for its macrod. An agent teammate's computer also wakes for a
message or mail for the teammate, and within 10 minutes of its next scheduled
firing (`next_wake_at`), and isn't hibernated while one is that close. Wakes
are admitted like starts.

## Change a live host

Edit the host through the control plane
([`teammates_admin hosts`](teammates-admin.md#hosts)). An edit
reads the host, changes only the flags given, asks for the host's name, and
is refused if the host changed since it was read. Incoherent settings
(watermarks must rise, ratios and durations be positive) are refused:

```bash
# Admit more awake memory on one host.
teammates_admin --env <env> hosts edit fc-host-1 --ram-allocation-percent 500
# Hibernate earlier and stop admitting sooner.
teammates_admin --env <env> hosts edit fc-host-1 \
  --memory-low-watermark-percent 65 --memory-high-watermark-percent 75
# Stop new purchases landing on a host (computers on it keep running).
teammates_admin --env <env> hosts edit fc-host-1 --admitting false
# Stop placing purchases once its pool is 80 % used.
teammates_admin --env <env> hosts edit fc-host-1 --pool-ceiling-percent 80
```

- Admission reads the row on every start, and placement on every purchase:
  watermark, freshness and pool ceiling changes
  apply at once.
- Sold and awake units (offers, `computer.capacity.*`) are recomputed when the
  host next registers, on the operator's next reconcile pass (every minute).
- The next overcommit pass (every 10 s) sends changed watermarks and the
  ceiling to the host agent.

## Diagnose

- Grafana, **Macro computers fleet** (hosts with
  `macro.firecrackerHost.alloy.enable`): host memory against the watermarks,
  awake vCPUs per core, the busiest and largest computers by `computer_id`,
  CPU held back by limits, host pressure, and memory sold per byte held.
  Raise a ratio only while pressure stays flat; a host whose CPU waiting
  climbs with few busy computers is short of CPU for another reason: check
  the host's own work and steal time first, and lower the CPU ratio only if
  neither explains it.
- Grafana, **Firecracker hosts: capacity**: fleet and per-host totals (cores,
  RAM, storage, vCPUs and memory limits committed, headroom to the default
  watermark), which hosts stopped reporting, and each host's running VMs.
- `computer.host.memory.used_ratio` against `…high_watermark_ratio` by `host`:
  how close each host is to refusing. `report_age` above 30 s means the host
  admits nothing.
- `computer.overcommit.refusals{reason}`: why starts and wakes wait, and
  (`pool_ceiling`, `stale_pool_report`) which hosts purchases passed over.
- `computer.host.pool.used_ratio` against `…ceiling_ratio` by `host`: how
  close each host's pool is to taking no purchases; `teammates_admin hosts
  list` shows `POOL_USED_PERCENT`. The `reserve` span carries the host
  chosen and every host passed over (`passed_over`).
- `computer.overcommit.hibernations{outcome:failed}`: relief could not free
  memory; the host keeps refusing until it can.
- Spans: `computer.overcommit.host` per host per pass, with
  `computer.overcommit.hibernate` and `computer.overcommit.wake` inside;
  `computer.overcommit.agent_wake`, `computer.overcommit.request_due_wakes`
  and `computer.overcommit.set_next_wake` in the operator;
  `computer.wake_for_prompt`, `computer.wake_for_message` (per posted
  message, with `computer.wake_audience`), `computer.wake_for_event` (per
  teammate wake, with `cause`, `coalesced` and `outcome`) and
  `computer.next_wake.record` in agent_harness_service.
- Which computers sleep: `teammates_admin --env <env> computers list --host
  <id> --hibernated true`. Their wake times are on the row (`SELECT id,
  wake_requested_at, next_wake_at FROM hosted_runtime WHERE id = ANY(...)`):
  a `next_wake_at` within 10 minutes keeps a computer awake, and a
  `wake_requested_at` that stays set means the host has had no room since.
