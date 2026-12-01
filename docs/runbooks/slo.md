# SLO burn-rate alerts

Runbook for the Grafana rules in the `SLOs` folder, built from
[`slo/objectives.nix`](../../infra/stacks/observability/nixos/grafana-provisioning/slo/objectives.nix)
([table](../../infra/stacks/observability/nixos/grafana-provisioning/slo/SLO.md)).
They are in shadow: they post to GoAlert's Notify service (the Macro Alerts
channel) and never page.

Each user-facing service has two objectives over a rolling 28 days:
availability (requests without a 5xx) and latency (requests answered within a
bound). The budget is what the objective allows to fail: 0.5 % of requests at
99.5 %. Burn rate is how fast it goes: at 1 it lasts exactly 28 days.

Each objective has two rules, each firing while either of its pairs of
windows burns:

| Rule | Pair | Fires while the burn rate is | Budget spent | Severity |
| --- | --- | --- | --- | --- |
| fast burn | 1h and 5m | above 14.4 over both | 2 % in an hour | critical |
| fast burn | 6h and 30m | above 6 over both | 5 % in six hours | critical |
| slow burn | 1d and 2h | above 3 over both | 10 % in a day | warning |
| slow burn | 3d and 6h | above 1 over both | 10 % in three days | warning |

The short window stops the alert soon after the burn stops. A pair whose
long window has fewer than 100 requests never fires. The load balancer's
windows end three minutes ago, as CloudWatch publishes a minute or two late.

## When one fires

1. Open the **SLOs** dashboard (the alert's `dashboard_url`) and open the service's
   row: the burn-rate graph shows when it started and whether it is
   availability or latency. Its load balancer numbers come from a copy in
   Mimir that is 10 to 15 minutes behind the alert, which reads CloudWatch:
   a burn that started minutes ago may not show yet.
2. Open the service page (the alert's `apm_url`) for which endpoints fail or
   slow down, and open its **Traces** row for their traces.
3. Open **Deploys** on the **On call** home dashboard: a burn that starts
   with a deploy is most often that deploy. Roll it back first, investigate
   after.
4. Availability burns count the service's own 5xx at the load balancer
   (`HTTPCode_Target_5XX_Count`). A 5xx from the load balancer itself (no
   healthy target) is not in the SLI: check the service's ECS tasks and target
   health when the service has stopped answering.
5. Latency burns count requests slower than the bound to their first byte.
   Look for a slow dependency (database, another service) in the slow traces.

A slow-burn warning with no fast burn is not an incident: the service is
spending its budget faster than it can afford over weeks. Open an issue for
its owners.

## Changing an objective

Edit the service in `objectives.nix` and run `nix run .#render` in
`infra/k8s/observability/cluster` (it rewrites `SLO.md`). Loosen an objective
the service can't meet only after deciding the users can live with it;
otherwise fix the service. Switch `alertSource` to `"spans"` once the
service's prod traces arrive and its row in the SLOs dashboard's **Server
spans** table, set to prod, shows both SLIs: the rules then read Mimir's span
metrics instead of CloudWatch. A rule whose queries find nothing stays quiet,
so a switch made too early silently stops its alerts.

The dashboards read a copy of the load balancer counts in Mimir (cluster
README, "CloudWatch metrics"). After adding a service, moving its target
group or changing a latency bound, run
`nix run .#backfill-alb -- --service <name>` in `infra/k8s/observability/cluster`
once the change is deployed: until then the copy has no history for it, and
the dashboards' latency SLI counts the past requests as too slow.

## Turning the rules off

Set `alertRules = false` in `objectives.nix` and render. That deletes them
from Grafana. To drop one service, move its name from `services` to
`retired`, which deletes its rules. Reverting the change that added them, or
deleting a service's entry, does not: Grafana keeps a provisioned rule whose
file is gone, and it would notify through the default route. To quiet them for a while instead, silence `shadow=slo` in Grafana.
