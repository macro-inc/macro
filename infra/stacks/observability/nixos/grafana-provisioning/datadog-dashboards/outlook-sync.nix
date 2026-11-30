{ lib, l }:
let
  env = ''deployment_environment="$env"'';
  health = ''${env}, sync_active="true", needs_reauth="false"'';
  mailbox = metric: "macro_outlook_mailbox_${metric}";
  perMailbox = title: metric: description: {
    inherit title description;
    targets = [ (l.prom "{{link_id}}" (l.deltaMax "$__interval" "link_id" (mailbox metric) env)) ];
    interval = "1m";
    legend = "table";
    dataLinks = [ linkTraces ];
    status = derived;
  };
  linkTraces = l.traces "This mailbox's sync spans" ''{resource.deployment.environment="$env" && name=~"outlook[.]sync[.].*" && (span.mailbox.link_id="''${__field.labels.link_id}" || span.link_id="''${__field.labels.link_id}")}'';
  syncTraces =
    extra:
    l.traces "Sync spans" ''{resource.deployment.environment="$env" && name=~"outlook[.]sync[.].*"${extra}}'';
  completed = ''{service_name=~"email-service.*", deployment_environment="$env"} |= "outlook import completed"'';
  derived = {
    data = "dev";
    fidelity = "same";
    note = "Same derived metric; a mailbox reading's largest value per step is the top of its histogram bucket (within a few per cent).";
  };
  count = {
    data = "dev";
    fidelity = "same";
    note = "Same derived count.";
  };
  graph = "macro_outlook_graph_request_seconds";
  throttledTraces = l.traces "Throttled Graph requests" ''{resource.deployment.environment="$env" && span.outlook.throttle_origin != nil && span.outlook.throttle_origin != "none"}'';
  graph429Traces = l.traces "Requests Graph answered 429" ''{resource.deployment.environment="$env" && span.outlook.throttle_origin = "graph"}'';
  unavailableTokenTraces = l.traces "Unavailable token lookups" ''{resource.deployment.environment="$env" && span.outlook.token_cache != nil && span.outlook.outcome = "unavailable"}'';
  tokenFailureTraces = l.traces "Failed token lookups" ''{resource.deployment.environment="$env" && span.outlook.token_cache != nil && span.outlook.outcome != "ok"}'';
in
{
  uid = "outlook-sync";
  title = "Outlook sync";
  source = "monitors/outlook-sync.ts";
  description = "Outlook mailbox import: progress and backlog per mailbox, deferrals, Microsoft Graph requests and throttling, token lookups, and completed imports. Runbook: docs/runbooks/outlook-sync.md.";
  variables = [ (l.envVariable "macro_outlook_sync") ];
  links = [
    (syncTraces "")
    (l.logs "Completed imports" completed)
  ];
  rows = [
    {
      title = "Progress";
      panels = [
        {
          title = "Imports per second";
          description = "Messages imported by `outlook.sync.reconcile`, per second.";
          unit = "reqps";
          targets = [
            (l.prom "imported" ''sum(sum_over_time(macro_outlook_sync{${env}, resource_name="outlook.sync.reconcile", outlook_outcome="imported"}[$__interval])) / ($__interval_ms / 1000)'')
          ];
          interval = "1m";
          links = [ (syncTraces " && name=\"outlook.sync.reconcile\"") ];
          status = count;
        }
        (perMailbox "Claimable messages by mailbox" "queued"
          "Messages waiting to be claimed for import, per mailbox."
        )
        (perMailbox "Parked messages by mailbox" "parked"
          "Messages parked until a retry time, per mailbox."
        )
        (perMailbox "Abandoned messages by mailbox" "abandoned" "Messages given up on, per mailbox.")
        (
          perMailbox "Oldest claimable message (s) by mailbox" "oldest_waiting_seconds"
            "Age of the oldest claimable message, per mailbox."
          // {
            unit = "s";
          }
        )
        (
          perMailbox "Seconds since the last import by mailbox" "seconds_since_last_import"
            "Time since each mailbox last imported a message."
          // {
            unit = "s";
            targets = [
              (l.prom "{{link_id}}" (
                l.deltaMin "$__interval" "link_id" (mailbox "seconds_since_last_import") env
              ))
            ];
          }
        )
        (
          perMailbox "Longest-due import round (s) by mailbox" "import_round_wait_seconds"
            "How long each mailbox's next import round has been due."
          // {
            unit = "s";
          }
        )
        {
          title = "Sync work by step and outcome";
          kind = "bars";
          targets = [
            (l.prom "{{resource_name}} {{outlook_outcome}}" (
              l.deltaSum "$__interval" "resource_name, outlook_outcome" "macro_outlook_sync" env
            ))
          ];
          interval = "1m";
          w = 16;
          dataLinks = [
            (syncTraces " && name=\"\${__field.labels.resource_name}\" && span.outlook.outcome=\"\${__field.labels.outlook_outcome}\"")
          ];
          status = count;
        }
      ];
    }
    {
      title = "Deferrals";
      panels = [
        {
          title = "Deferrals by reason";
          kind = "bars";
          targets = [
            (l.prom "{{outlook_defer_reason}}" (
              l.deltaSum "$__interval" "outlook_defer_reason" "macro_outlook_sync"
                ''${env}, outlook_outcome="deferred"''
            ))
          ];
          interval = "1m";
          w = 12;
          dataLinks = [
            (syncTraces " && span.outlook.defer_reason=\"\${__field.labels.outlook_defer_reason}\"")
          ];
          status = count;
        }
        {
          title = "Failed sync work by step";
          kind = "bars";
          targets = [
            (l.prom "{{resource_name}}" (
              l.deltaSum "$__interval" "resource_name" "macro_outlook_sync" ''${env}, outlook_outcome="failed"''
            ))
          ];
          interval = "1m";
          w = 12;
          dataLinks = [ (syncTraces " && name=\"\${__field.labels.resource_name}\" && status=error") ];
          status = count;
        }
      ];
    }
    {
      title = "Graph";
      panels = [
        {
          title = "Graph requests by status";
          kind = "bars";
          targets = [
            (l.prom "{{http_status_code}}" (l.deltaCount "$__interval" "http_status_code" graph env))
          ];
          interval = "1m";
          status = count;
        }
        {
          title = "Throttled Graph requests by origin (gate refused, or Graph answered 429)";
          kind = "bars";
          targets = [
            (l.prom "{{outlook_throttle_origin}}" (
              l.deltaCount "$__interval" "outlook_throttle_origin" graph
                ''${env}, outlook_throttle_origin!="none"''
            ))
          ];
          interval = "1m";
          links = [ throttledTraces ];
          status = count;
        }
        {
          title = "Graph request p95 (ms), requests that reached Graph";
          description = "From the native histogram of every request, not sampled spans.";
          unit = "s";
          targets = [
            (l.prom "{{http_status_code}}" (
              l.deltaQuantile "0.95" "$__interval" "http_status_code" graph
                ''${env}, outlook_throttle_origin!="gate"''
            ))
          ];
          interval = "5m";
          links = [
            (l.traces "Slow Graph requests" ''{resource.deployment.environment="$env" && span.outlook.throttle_origin != "gate" && span.outlook.throttle_origin != nil && duration > 2s}'')
          ];
          status = derived // {
            note = "p95 from the same distribution (seconds; Datadog divides nanoseconds).";
          };
        }
      ];
    }
    {
      title = "Tokens";
      panels = [
        {
          title = "Token lookups by outcome and cache";
          kind = "bars";
          targets = [
            (l.prom "{{outlook_outcome}} {{outlook_token_cache}}" (
              l.deltaSum "$__interval" "outlook_outcome, outlook_token_cache" "macro_outlook_token_acquire" env
            ))
          ];
          interval = "1m";
          w = 12;
          status = count;
        }
        {
          title = "Token lookup failures by authentication-service status";
          kind = "bars";
          targets = [
            (l.prom "{{outlook_outcome}} {{http_status_code}}" (
              l.deltaSum "$__interval" "outlook_outcome, http_status_code" "macro_outlook_token_acquire"
                ''${env}, outlook_outcome!="ok"''
            ))
          ];
          interval = "1m";
          w = 12;
          links = [ tokenFailureTraces ];
          status = count;
        }
      ];
    }
    {
      title = "Imports";
      panels = [
        {
          title = "Time to import (s) against messages, per completed import";
          description = "Each completed import's duration and message count, from its `outlook import completed` line.";
          unit = "s";
          targets = [
            (l.loki "{{link_id}} seconds" "max by (link_id) (max_over_time(${completed} | unwrap duration_seconds [$__interval]))")
            (l.loki "{{link_id}} messages" "max by (link_id) (max_over_time(${completed} | unwrap messages [$__interval]))")
          ];
          overrides = [
            {
              matcher = {
                id = "byFrameRefID";
                options = "B";
              };
              properties = [
                {
                  id = "unit";
                  value = "short";
                }
                {
                  id = "custom.axisPlacement";
                  value = "right";
                }
                {
                  id = "custom.drawStyle";
                  value = "points";
                }
              ];
            }
          ];
          w = 12;
          status = {
            data = "none";
            fidelity = "approx";
            note = "Two series on two axes for Datadog's scatter of messages against duration. No completed import in dev's logs this week.";
          };
        }
        {
          title = "Completed imports";
          kind = "logs";
          targets = [ (l.lokiStream completed) ];
          w = 12;
          status = {
            data = "none";
            fidelity = "same";
            note = "No completed import in dev's logs this week.";
          };
        }
      ];
    }
    {
      title = "Monitor windows";
      panels = [
        {
          title = "Outlook mailbox sync stalled";
          description = "1 while a syncing mailbox has had a claimable message for 5 minutes and nothing imported in the last 5 (per minute).";
          targets = [
            (l.prom "{{link_id}}" "clamp_max(${
              l.deltaMin "1m" "link_id" (mailbox "oldest_waiting_seconds") health
            } / 300, 1) - clamp_max(${l.deltaMax "1m" "link_id" (mailbox "imported_5m") health}, 1)")
          ];
          thresholds.critical = 1;
          dataLinks = [ linkTraces ];
          status = derived;
        }
        {
          title = "Outlook message parked too long";
          unit = "s";
          targets = [
            (l.prom "{{link_id}}" (l.deltaMax "5m" "link_id" (mailbox "parked_until_max_seconds") env))
          ];
          thresholds = {
            critical = 1800;
            warning = 900;
          };
          dataLinks = [ linkTraces ];
          status = derived;
        }
        {
          title = "Outlook Graph throttling mailbox sync";
          description = "Requests Graph answered 429, over 15 minutes, against every request that reached Graph plus 100 (so a quiet period doesn't fire).";
          unit = "percentunit";
          targets = [
            (l.prom "throttled" "${
              l.deltaCount "15m" "" graph ''${env}, outlook_throttle_origin="graph"''
            } / (${l.deltaCount "15m" "" graph ''${env}, outlook_throttle_origin!="gate"''} + 100)")
          ];
          thresholds = {
            critical = 0.1;
            warning = 0.02;
          };
          links = [ graph429Traces ];
          status = count;
        }
        {
          title = "Outlook token lookups failing";
          unit = "percentunit";
          targets = [
            (l.prom "unavailable" "${
              l.deltaSum "1h" "" "macro_outlook_token_acquire" ''${env}, outlook_outcome="unavailable"''
            } / (${l.deltaSum "1h" "" "macro_outlook_token_acquire" env} + 100)")
          ];
          thresholds = {
            critical = 0.05;
            warning = 0.01;
          };
          links = [ unavailableTokenTraces ];
          status = count;
        }
        {
          title = "Outlook mailboxes newly needing reauthorization";
          description = "Mailboxes needing reauthorization now, less an hour ago.";
          targets = [
            (l.prom "new" ''(count(sum by (link_id) (count_over_time(macro_outlook_mailbox_queued{${env}, needs_reauth="true"}[5m]))) or vector(0)) - (count(sum by (link_id) (count_over_time(macro_outlook_mailbox_queued{${env}, needs_reauth="true"}[5m] offset 1h))) or vector(0))'')
          ];
          thresholds = {
            critical = 3;
            warning = 1;
          };
          status = count // {
            note = "Same count of mailboxes against an hour earlier.";
          };
        }
        {
          title = "Outlook sync deferred on persistence errors";
          kind = "bars";
          targets = [
            (l.prom "persistence" (
              l.deltaSum "15m" "" "macro_outlook_sync" ''${env}, outlook_defer_reason="persistence"''
            ))
          ];
          thresholds = {
            critical = 500;
            warning = 150;
          };
          links = [ (syncTraces " && span.outlook.defer_reason=\"persistence\"") ];
          status = count;
        }
      ];
    }
  ];
}
