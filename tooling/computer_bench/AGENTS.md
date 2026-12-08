# computer-bench

Benchmarks and guest checks for Macro computers on Firecracker hosts: Buy ->
running -> macrod connected -> first agent reply through a real control plane,
and whether a guest works (packages, cargo, Docker, browsers, persistence
across stop/start and hibernate). Not shipped; run by hand against bench
hosts. `README.md` covers running each script and its settings.

## Gotchas

- Never target production hosts or data: the scripts create and destroy
  computers by name and id. Use only test computers and datasets owned by
  your run, and coordinate budgets on shared test hosts.
- Timed numbers only under the host's timed lock (`TIMED_LOCK`, `timed.sh`)
  with host load < 2; record load and the control plane's host with results.
  Builds, functional runs and other guests on the host invalidate a run.
- Compare backends only from the same control plane and guest image.
- The first prompt right after a computer reports ready can be lost (macrod
  opens its trigger stream only after its agent is bound); `e2e.py` resends
  every 5 s and records `first_prompt_lost`.
- Every purchase and release invoices the team's Stripe test subscription,
  and Stripe caps invoices per subscription per day: after a few dozen runs
  purchases stay "purchasing" (429 in auth's log). Seed again with a new
  `--state` file to move the team to a fresh subscription.
- Without `--stack`, `e2e.py --agent` skips spans unless given `--tempo-url`,
  and host load and clock offset without `--host-cmd`; `t_*_created` are the
  server's clock.
- `zfs-block-cloning-check.py` is root-only and creates and destroys only its
  own children in a dataset you own.

## Checks

- `python3 -m unittest discover tooling/computer-bench`
- `shellcheck tooling/computer-bench/*.sh tooling/computer-bench/backends/*.sh`
