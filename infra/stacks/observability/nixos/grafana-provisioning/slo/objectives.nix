# Service level objectives: the one place to change them. The alert rules,
# the "SLOs" dashboard, the on-call home dashboard and SLO.md (rendered by
# `nix run .#render` in infra/k8s/observability/cluster) all read this file.
#
# Each user-facing service has two objectives over a rolling `windowDays`:
#
# - `availability`: the percentage of requests that don't fail with a 5xx.
# - `latency`: `percent` of requests answered within `seconds`. `seconds` is
#   one of the span metrics' histogram bounds (0.128, 0.256, 0.512, 1.024,
#   2.048, 4.096, 8.192), so traces and the load balancer measure the same
#   thing.
#
# An SLI has two sources:
#
# - `alb`: the service's prod target group on the load balancer (CloudWatch
#   AWS/ApplicationELB, us-east-1): `HTTPCode_Target_5XX_Count` over
#   `RequestCount`, and `TargetResponseTime` (time to the response's first
#   byte) as `TC(:seconds)` over `SampleCount`. The load balancer's own 5xx
#   (no healthy target) are counted per load balancer only, so they are not
#   in any service's SLI. The cluster's cloudwatch-metrics Alloy copies the
#   same four counts into Mimir in 5-minute buckets (`albMetrics` in
#   default.nix), for the dashboards. It finds a target group
#   by its `project` tag (`alb.project`), so a new or moved target group needs
#   that tag right, and its history backfilled (`nix run .#backfill-alb` in
#   infra/k8s/observability/cluster), as does a changed latency `seconds`.
# - `spans`: the service's server spans (Mimir `traces_spanmetrics_*`, any
#   environment): `http_response_status_code` 5xx over spans with a status
#   code, and the latency histogram's share within `seconds` (native
#   `traces_spanmetrics_latency`, or the classic `le="<seconds>"` bucket).
#   A span lasts until the response body ends, so streamed responses count
#   their whole stream.
#
# Prod's alert rules read `alertSource` (per service, or the default below).
# They read the load balancer until prod sends traces. Switch a service to
# "spans" only once its row in the SLOs dashboard's "Server spans" table, set
# to prod, shows both SLIs: a rule whose queries find nothing stays quiet.
# Spans also stop the rules' CloudWatch requests (about $50 a month for all of
# them, as each Grafana replica evaluates every rule).
#
# `alertRules = false` turns the rules off by deleting them from Grafana; a
# revert would leave them running. For the same reason, a service taken out
# of `services` goes into `retired` (its `service` name), which deletes its
# rules.
#
# `measured` records what each objective was proposed from: the 28 days to
# 2026-11-30 at the load balancer. The rule: the tightest of 99.99, 99.95,
# 99.9, 99.5, 99 that left at least a quarter of the budget (services under
# 100k requests a day: at most 99.9, or a few errors burn it), and 99 % within
# the smallest bound from 0.128 s that left a quarter of that budget (95 %
# where none up to 4.096 s did).
{
  windowDays = 28;
  alertSource = "alb";
  alertRules = true;
  retired = [ ];

  services = [
    {
      service = "cloud-storage-service";
      title = "Cloud storage";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-cloud-storage-service-tg/efcc30d4d72a4d50";
        project = "cloud-storage-service";
      };
      availability = 99.5;
      latency = {
        seconds = 1.024;
        percent = 99;
      };
      measured = "7.6M requests a day; 99.911 % without 5xx (99.9 would have used 89 % of its budget); 99.26 % within 1.024 s, p99 671 ms.";
    }
    {
      service = "authentication-service";
      title = "Authentication";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-authentication-service-tg/6457a6700b0c522c";
        project = "authentication-service";
      };
      availability = 99.9;
      latency = {
        seconds = 0.256;
        percent = 99;
      };
      measured = "4.9M requests a day; 99.948 % without 5xx from 11-02 to 11-23, then 84 to 90 % a day since 2026-11-24 00:00 UTC (about a million 5xx a day), so the budget is spent; 99.58 % within 0.256 s. The direct load balancer (authentication-service-alb-prod, 1 % of its traffic) is not counted.";
    }
    {
      service = "connection-gateway";
      title = "Connection gateway";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-connection-gateway-tg/3c4bcedb38b609a4";
        project = "connection-gateway";
      };
      availability = 99.99;
      latency = {
        seconds = 0.128;
        percent = 99;
      };
      measured = "3.0M requests a day; 12 5xx in 28 days; 99.97 % within 0.128 s (to the websocket upgrade).";
    }
    {
      service = "fusionauth";
      title = "FusionAuth";
      alb = {
        loadBalancer = "app/fusionauth-alb-prod/a700e4b7eedde8bc";
        targetGroup = "targetgroup/fusionauth-tg-prod/56b463450eced819";
        project = "fusion-auth";
      };
      availability = 99.99;
      latency = {
        seconds = 0.128;
        percent = 99;
      };
      measured = "1.5M requests a day; 36 5xx in 28 days; 99.79 % within 0.128 s. Sends no traces: load balancer only.";
    }
    {
      service = "static-file-service";
      title = "Static files";
      alb = {
        loadBalancer = "app/static-file-service-alb-prod/1fb34755c33ec300";
        targetGroup = "targetgroup/static-file-service-tg-prod/7b07415b70731fb9";
        project = "static-file-service";
      };
      availability = 99.99;
      latency = {
        seconds = 0.128;
        percent = 99;
      };
      measured = "1.2M requests a day; no 5xx in 28 days; 99.89 % within 0.128 s.";
    }
    {
      service = "email-service";
      title = "Email";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-email-service-tg/749488f725379ace";
        project = "email-service";
      };
      availability = 99.99;
      latency = {
        seconds = 0.512;
        percent = 99;
      };
      measured = "542k requests a day; 99.996 % without 5xx (42 % of the budget); 99.38 % within 0.512 s.";
    }
    {
      service = "agent-harness-service";
      title = "Agent harness";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-agent-harness-service-tg/d5af309ef5dd7efb";
        project = "agent-harness-service";
      };
      availability = 99.5;
      latency = {
        seconds = 2.048;
        percent = 99;
      };
      measured = "364k requests a day; 99.908 % without 5xx (99.9 would have used 92 %); 99.49 % within 2.048 s to the first byte, p99 1.2 s.";
    }
    {
      service = "calendar-service";
      title = "Calendar";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-calendar-service-tg/cd6db2ae978f1a86";
        project = "calendar-service";
      };
      availability = 99.5;
      latency = {
        seconds = 0.256;
        percent = 99;
      };
      measured = "46k requests a day; 99.917 % without 5xx (99.9 would have used 83 %, one day at 98.3 %); 99.43 % within 0.256 s.";
    }
    {
      service = "lexical-service";
      title = "Lexical";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-lexical-service-tg/cb554d8517bbf332";
        project = "lexical-service";
      };
      availability = 99.5;
      latency = {
        seconds = 4.096;
        percent = 99;
      };
      measured = "45k requests a day; 99.730 % without 5xx (54 % of the budget); 99.25 % within 2.048 s (no margin), 99.51 % within 4.096 s.";
    }
    {
      service = "macro-connect";
      title = "Macro Connect";
      alb = {
        loadBalancer = "app/macro-connect-prod-alb-6b22a57/41074eb7b1361a9b";
        targetGroup = "targetgroup/prod-ee37c85f29753d2f3cb06a429b/2c6a8e802915b53a";
        project = "macro-connect";
      };
      availability = 99.9;
      latency = {
        seconds = 4.096;
        percent = 99;
      };
      measured = "46k requests a day; 6 5xx in 28 days (to 2026-12-07); 99.06 % within 0.256 s (98.22 % in the last 7 days), 99.85 % within 1.024 s, 99.96 % within 2.048 s, 99.99 % within 4.096 s. Its MCP proxy's first byte is the vendor's tool answer (p50 0.5 to 1 s, p99 3 to 5 s for GitHub and PostHog), so a tighter bound measures vendors, not Connect, and tightens as users move to it. Built in its own repository; its traces use whatever service name it sends.";
    }
    {
      service = "preview-gateway";
      title = "Preview gateway";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/preview-gateway-prod-tg/5b68edb86d7eaa90";
        project = "preview-gateway";
      };
      availability = 99.9;
      latency = {
        seconds = 0.256;
        percent = 99;
      };
      measured = "27k requests a day; 99.995 % without 5xx; 99.50 % within 0.256 s.";
    }
    {
      service = "notification-service";
      title = "Notifications";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-notification-service-tg/971753bb85795da6";
        project = "notifications";
      };
      availability = 99.9;
      latency = {
        seconds = 0.128;
        percent = 99;
      };
      measured = "25k requests a day; no 5xx in 28 days; 99.77 % within 0.128 s.";
    }
    {
      service = "contacts-service";
      title = "Contacts";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-contacts-service-tg/b084b26b03230022";
        project = "contacts";
      };
      availability = 99.9;
      latency = {
        seconds = 4.096;
        percent = 99;
      };
      measured = "24k requests a day; no 5xx in 28 days; 98.57 % within 2.048 s, 99.93 % within 4.096 s (p95 279 ms, p99 2.6 s).";
    }
    {
      service = "image-proxy-service";
      title = "Image proxy";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-image-proxy-service-tg/72675827f5304184";
        project = "image-proxy-service";
      };
      availability = 99.5;
      latency = {
        seconds = 1.024;
        percent = 99;
      };
      measured = "21k requests a day; 99.805 % without 5xx (39 % of the budget); 99.72 % within 1.024 s.";
    }
    {
      service = "unfurl-service";
      title = "Link previews";
      alb = {
        loadBalancer = "app/prod-gateway-alb/8e99d35bdc70b1c9";
        targetGroup = "targetgroup/prod-unfurl-service-tg/963012c694d87841";
        project = "unfurl-service";
      };
      availability = 99;
      latency = {
        seconds = 4.096;
        percent = 95;
      };
      measured = "3.8k requests a day, fetching other sites; 99.289 % without 5xx (71 % of the budget); 98.09 % within 4.096 s (p95 2.5 s).";
    }
  ];

  # Prod target groups left out, and why. Not read by anything; for whoever
  # adds one.
  excluded = {
    "ah-egress-gateway-prod-tg" =
      "Agent sandboxes' outbound proxy, not user-facing (1.0M requests a day, 99.867 %).";
    "authentication-service-tg-prod" =
      "Authentication's direct load balancer: 1 % of its traffic, the gateway's target group is the SLI.";
    "macro-gql-service-tg-prod, convert-service-tg-prod, pvgw-http-prod, document-processing-tg-prod, prod-search-processing-tg, pdf-service-tg-prod" =
      "Under 1,000 requests a day: a single error would set off a burn alert.";
  };
}
