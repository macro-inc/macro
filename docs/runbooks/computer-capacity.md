# Computer capacity

Macro computers are sold in units (8 GiB or 4 vCPUs, whichever needs more) on
bare-metal hosts. A host sells `awake capacity × oversell factor` units,
and a computer holds its units from reservation until it is released, whether
it is running or stopped. A purchase that no host can fit is refused ("No
capacity for a computer right now") and the offer shows Sold out.

agent_harness_service gauges this every reconcile pass as
`computer.capacity.allocated` and `computer.capacity.total`
(`scope:host|fleet`, `resource:sold_units|vcpus|memory_gib|disk_gib`).
The monitors in `infra/stacks/monitoring/monitors/computer-capacity.ts` warn at 70% and
alert at 85% of sold units, per host and across the fleet.

## Order another box

1. Open the Computer capacity alerts dashboard linked from the alert and check
   whether one host or the whole fleet is filling. A full host with room
   elsewhere still sells computers on another host.
2. Order another bare-metal host and bring it up as a runtime host
   (`nix/hosts/README.md`). It registers its capacity when its operator starts.
3. Released computers free their units at once; nothing else needs to be
   cleaned up to make room. A reservation holds its units until it converts
   (`computer reservation unconverted` at error level, and
   `computer.reservation.unconverted`, when one is stuck past 15 minutes).

Sold disk is reported (`resource:disk_gib`) with no total: it is thin, so
sold GiB say little about the pool. What the pool actually holds is
`computer.host.pool.used_ratio` per host; a host above its
`pool_ceiling_percent` (85 % by default) takes no purchases, and with every
host there the offer shows Sold out ([overcommit](computer-overcommit.md#what-happens-as-the-storage-pool-fills)).
