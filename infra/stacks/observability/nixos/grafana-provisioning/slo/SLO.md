# Service level objectives

Generated from `objectives.nix` by `nix run .#render` in
`infra/k8s/observability/cluster`; change the objectives there. Over a
rolling 28 days. Alert rules (`SLOs` folder in
Grafana) read the source in the last column; they are in shadow: they
notify GoAlert's Notify service and never page. Burn-rate windows and
what to do when one fires: [the runbook](../../../../../../docs/runbooks/slo.md).

| Service | Availability | Latency | Alerts read | Proposed from (28 days to 2026-11-30, load balancer) |
| --- | --- | --- | --- | --- |
| `cloud-storage-service` | 99.5 % | 99 % within 1.024 s | load balancer | 7.6M requests a day; 99.911 % without 5xx (99.9 would have used 89 % of its budget); 99.26 % within 1.024 s, p99 671 ms. |
| `authentication-service` | 99.9 % | 99 % within 0.256 s | load balancer | 4.9M requests a day; 99.948 % without 5xx from 11-02 to 11-23, then 84 to 90 % a day since 2026-11-24 00:00 UTC (about a million 5xx a day), so the budget is spent; 99.58 % within 0.256 s. The direct load balancer (authentication-service-alb-prod, 1 % of its traffic) is not counted. |
| `connection-gateway` | 99.99 % | 99 % within 0.128 s | load balancer | 3.0M requests a day; 12 5xx in 28 days; 99.97 % within 0.128 s (to the websocket upgrade). |
| `fusionauth` | 99.99 % | 99 % within 0.128 s | load balancer | 1.5M requests a day; 36 5xx in 28 days; 99.79 % within 0.128 s. Sends no traces: load balancer only. |
| `static-file-service` | 99.99 % | 99 % within 0.128 s | load balancer | 1.2M requests a day; no 5xx in 28 days; 99.89 % within 0.128 s. |
| `email-service` | 99.99 % | 99 % within 0.512 s | load balancer | 542k requests a day; 99.996 % without 5xx (42 % of the budget); 99.38 % within 0.512 s. |
| `agent-harness-service` | 99.5 % | 99 % within 2.048 s | load balancer | 364k requests a day; 99.908 % without 5xx (99.9 would have used 92 %); 99.49 % within 2.048 s to the first byte, p99 1.2 s. |
| `calendar-service` | 99.5 % | 99 % within 0.256 s | load balancer | 46k requests a day; 99.917 % without 5xx (99.9 would have used 83 %, one day at 98.3 %); 99.43 % within 0.256 s. |
| `lexical-service` | 99.5 % | 99 % within 4.096 s | load balancer | 45k requests a day; 99.730 % without 5xx (54 % of the budget); 99.25 % within 2.048 s (no margin), 99.51 % within 4.096 s. |
| `macro-connect` | 99.9 % | 99 % within 4.096 s | load balancer | 46k requests a day; 6 5xx in 28 days (to 2026-12-07); 99.06 % within 0.256 s (98.22 % in the last 7 days), 99.85 % within 1.024 s, 99.96 % within 2.048 s, 99.99 % within 4.096 s. Its MCP proxy's first byte is the vendor's tool answer (p50 0.5 to 1 s, p99 3 to 5 s for GitHub and PostHog), so a tighter bound measures vendors, not Connect, and tightens as users move to it. Built in its own repository; its traces use whatever service name it sends. |
| `preview-gateway` | 99.9 % | 99 % within 0.256 s | load balancer | 27k requests a day; 99.995 % without 5xx; 99.50 % within 0.256 s. |
| `notification-service` | 99.9 % | 99 % within 0.128 s | load balancer | 25k requests a day; no 5xx in 28 days; 99.77 % within 0.128 s. |
| `contacts-service` | 99.9 % | 99 % within 4.096 s | load balancer | 24k requests a day; no 5xx in 28 days; 98.57 % within 2.048 s, 99.93 % within 4.096 s (p95 279 ms, p99 2.6 s). |
| `image-proxy-service` | 99.5 % | 99 % within 1.024 s | load balancer | 21k requests a day; 99.805 % without 5xx (39 % of the budget); 99.72 % within 1.024 s. |
| `unfurl-service` | 99 % | 95 % within 4.096 s | load balancer | 3.8k requests a day, fetching other sites; 99.289 % without 5xx (71 % of the budget); 98.09 % within 4.096 s (p95 2.5 s). |

Left out:

- `ah-egress-gateway-prod-tg`: Agent sandboxes' outbound proxy, not user-facing (1.0M requests a day, 99.867 %).
- `authentication-service-tg-prod`: Authentication's direct load balancer: 1 % of its traffic, the gateway's target group is the SLI.
- `macro-gql-service-tg-prod, convert-service-tg-prod, pvgw-http-prod, document-processing-tg-prod, prod-search-processing-tg, pdf-service-tg-prod`: Under 1,000 requests a day: a single error would set off a burn alert.

Rules: 60, one per service, objective and
tier.
