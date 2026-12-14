# infra/stacks/monitoring/monitors/outlook-sync.ts
#
# None of these monitors is deployed to Datadog. They read derived metrics
# computed from email-service's `outlook mailbox health` log line and its
# Outlook spans (infra/k8s/observability/cluster/modules/derived-metrics):
# dev's reach them today, prod's when the service's prod sending is turned on.
{ q, ... }:
let
  monitor =
    attrs:
    {
      datadogId = null;
      route = "notify";
      environment = "prod";
      service = "email-service";
    }
    // attrs;
  noProd = " No data until email-service's prod logs and spans reach the cluster.";
  # A mailbox health field, a distribution per `link_id`. Each mailbox logs
  # its health once a minute, so a minute's average is that minute's reading
  # (exact, where a quantile is only within a bucket).
  reading =
    field: filter:
    ''histogram_avg(sum by (link_id) (sum_over_time(macro_outlook_mailbox_${field}{deployment_environment="prod"${filter}}[1m])))'';
  syncing = '', sync_active="true", needs_reauth="false"'';
  devAgrees = "The same query on dev, 2026-11-26 to 11-30, and Datadog's on its dev metrics never rose above 0, for the same three mailboxes.";
  graphRequests =
    filter:
    ''histogram_count(sum(sum_over_time(macro_outlook_graph_request_seconds{deployment_environment="prod"${filter}}[15m])))'';
  tokens =
    filter:
    ''sum(sum_over_time(macro_outlook_token_acquire{deployment_environment="prod"${filter}}[1h]))'';
  # Mailboxes needing reauthorization that reported in each five-minute
  # bucket, at the most of the two buckets of a 10-minute window.
  reauth =
    offset:
    ''max_over_time(count(count by (link_id) (count_over_time(macro_outlook_mailbox_queued{deployment_environment="prod", needs_reauth="true"}[5m])))[10m:5m]${offset})'';
in
{
  source = "monitors/outlook-sync.ts";
  interval = "1m";
  monitors = [
    (monitor {
      monitor = "outlook-mailbox-stalled";
      name = "[PROD] Outlook mailbox sync stalled";
      inputs = [
        {
          id = "stalled";
          query = q.prometheus "max(min_over_time((clamp_max(${reading "oldest_waiting_seconds" syncing} / 300, 1) - clamp_max(${reading "imported_5m" syncing}, 1))[10m:1m]))";
        }
      ];
      window = 600;
      delay = 120;
      comparator = ">=";
      critical = 1;
      noData = "KeepLast";
      translation = "Per syncing mailbox, each minute's oldest waiting message over 5 minutes old (capped at 1) less whether it imported any in the last 5 minutes (capped at 1), at its lowest over the minutes of the last 10 that have a reading, then maximized across all mailboxes to match Datadog's `notify_by: *`: 1 means at least one mailbox had a message waiting over 5 minutes and nothing imported in every reading, firing once for all affected mailboxes.${noProd}";
      comparison = "Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog. ${devAgrees}";
    })
    (monitor {
      monitor = "outlook-message-parked-too-long";
      name = "[PROD] Outlook message parked too long";
      inputs = [
        {
          id = "seconds";
          query = q.prometheus "max(max_over_time(${reading "parked_until_max_seconds" ""}[5m:1m]))";
        }
      ];
      window = 300;
      comparator = ">";
      critical = 1800;
      warning = 900;
      noData = "KeepLast";
      translation = "Across all mailboxes, the longest a parked message still waits at its highest of the last 5 minutes' readings, matching Datadog's `notify_by: *` so the rule fires once rather than per mailbox.${noProd}";
      comparison = "Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog. ${devAgrees}";
    })
    (monitor {
      monitor = "outlook-graph-throttling";
      name = "[PROD] Outlook Graph throttling mailbox sync";
      inputs = [
        {
          id = "share";
          query = q.prometheus "${graphRequests '', outlook_throttle_origin="graph"''} / (${graphRequests '', outlook_throttle_origin!="gate"''} + 100)";
        }
      ];
      window = 900;
      comparator = ">";
      critical = 0.1;
      warning = 0.02;
      translation = "Graph requests Graph throttled in 15 minutes over those not held by the mailbox gate plus 100, as Datadog sums each count over the window before dividing. No throttled request means no value, which is OK.${noProd}";
    })
    (monitor {
      monitor = "outlook-token-failures";
      name = "[PROD] Outlook token lookups failing";
      inputs = [
        {
          id = "share";
          query = q.prometheus "${tokens '', outlook_outcome="unavailable"''} / (${tokens ""} + 100)";
        }
      ];
      window = 3600;
      comparator = ">";
      critical = 0.05;
      warning = 0.01;
      translation = "Token lookups that found no token in an hour over all of them plus 100. No failed lookup means no value, which is OK.${noProd}";
      comparison = "Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog, which has no series of the metric. On dev the same query peaked at 0.0135 in the week to 2026-11-30, past the warning threshold.";
    })
    (monitor {
      monitor = "outlook-reauthorization-spike";
      name = "[PROD] Outlook mailboxes newly needing reauthorization";
      inputs = [
        {
          id = "new";
          query = q.prometheus "(${reauth ""} or vector(0)) - (${reauth " offset 1h"} or vector(0))";
        }
      ];
      window = 600;
      comparator = ">";
      critical = 3;
      warning = 1;
      translation = "Mailboxes needing reauthorization that reported health in a five-minute bucket, the most of the last 10 minutes' two buckets, less the same an hour earlier: Datadog's `change(max(last_10m),last_1h)` of `count_not_null`.${noProd}";
    })
    (monitor {
      monitor = "outlook-persistence-errors";
      name = "[PROD] Outlook sync deferred on persistence errors";
      inputs = [
        {
          id = "deferred";
          query = q.prometheus ''sum(sum_over_time(macro_outlook_sync{deployment_environment="prod", outlook_defer_reason="persistence"}[15m]))'';
        }
      ];
      window = 900;
      comparator = ">";
      critical = 500;
      warning = 150;
      translation = "Outlook sync spans deferred for a persistence error in 15 minutes.${noProd}";
    })
  ];
}
