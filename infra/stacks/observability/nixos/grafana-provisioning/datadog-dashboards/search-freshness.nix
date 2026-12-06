{ lib, l }:
let
  spsSel = ''deployment_environment="$env", job=~"search-processing.*|search_processing_service"'';
  probeSel = ''deployment_environment="$env", job=~"search-freshness-probe|search_freshness_probe"'';
  pending = "search_index_oldest_pending_ms_milliseconds";
  lag = "search_index_lag_ms_milliseconds";
  rounds = "search_freshness_probe_rounds_total";
  rustMetrics = {
    data = "local";
    fidelity = "same";
    note = "Same instrument under its Prometheus name. Only local runs send Rust service metrics to Grafana; prod's go to the Datadog agent alone (crates/platform/macro_entrypoint exports metrics to one endpoint).";
  };
  predicted = rustMetrics // {
    data = "none";
    note = "Name predicted from the instrument (no series yet, even locally). ${rustMetrics.note}";
  };
  inc =
    window: by: metric: selector:
    l.increaseSum window by metric selector;
  spsTraces = l.traces "Indexer traces" ''{resource.service.name=~"search-processing.*" && resource.deployment.environment="$env"}'';
  probeTraces = l.traces "Probe traces" ''{resource.service.name="search-freshness-probe" && resource.deployment.environment="$env"}'';
in
{
  uid = "search-freshness";
  title = "Search freshness";
  source = "monitors/search-freshness.ts";
  description = "How far search indexing is behind, what it lost, and the end-to-end probe that writes a change and waits for search to show it. Runbook: docs/runbooks/search-freshness.md.";
  variables = [
    (l.customVariable "env" "Environment" [
      "prod"
      "dev"
      "local"
    ])
  ];
  links = [
    spsTraces
    probeTraces
  ];
  rows = [
    {
      title = "Monitor windows";
      panels = [
        {
          title = "Search indexing behind on live changes";
          unit = "s";
          targets = [
            (l.prom "{{entity_type}}" ''max by (entity_type) (${pending}{${spsSel}, topic!="macro.email"}) / 1000'')
          ];
          thresholds = {
            critical = 60;
            warning = 30;
          };
          links = [ spsTraces ];
          status = rustMetrics;
        }
        {
          title = "Search indexing of email far behind";
          unit = "h";
          targets = [ (l.prom "email" ''max(${pending}{${spsSel}, topic="macro.email"}) / 3600000'') ];
          thresholds = {
            critical = 24;
            warning = 6;
          };
          status = rustMetrics;
        }
        {
          title = "Search email backlog within a day of Kafka retention";
          unit = "d";
          targets = [ (l.prom "email" ''max(${pending}{${spsSel}, topic="macro.email"}) / 86400000'') ];
          thresholds = {
            critical = 6;
            warning = 5;
          };
          status = rustMetrics;
        }
        {
          title = "Search backlog within a day of Kafka retention";
          unit = "d";
          targets = [
            (l.prom "{{topic}}" ''max by (topic) (${pending}{${spsSel}, topic!="macro.email"}) / 86400000'')
          ];
          thresholds = {
            critical = 6;
            warning = 5;
          };
          status = rustMetrics;
        }
        {
          title = "Search bulk index writes keep failing items";
          description = "The fewest failed items in any 5 minutes of the last 30, per entity type and failure: above 0 means every 5 minutes failed some.";
          targets = [
            (l.prom "{{entity_type}} {{failure}}" "min_over_time((${
              inc "5m" "entity_type, failure" "search_index_failed_bulk_items_total" spsSel
            })[30m:5m])")
          ];
          thresholds.critical = 0;
          status = predicted;
        }
        {
          title = "Search events committed without reaching the index";
          kind = "bars";
          targets = [
            (l.prom "{{entity_type}}" (inc "15m" "entity_type" "search_index_dropped_events_total" spsSel))
          ];
          thresholds.critical = 0;
          status = rustMetrics;
        }
        {
          title = "Search indexer reset a Kafka position after an error";
          kind = "bars";
          targets = [ (l.prom "{{topic}}" (inc "10m" "topic" "kafka_consumer_offset_resets_total" spsSel)) ];
          thresholds.critical = 0;
          status = predicted;
        }
        {
          title = "Search indexer reports no live backlog readings";
          kind = "stat";
          description = "1 while the indexer reports a live backlog reading, 0 when it has gone silent (Datadog's no-data monitor).";
          targets = [
            (l.prom "readings" ''count(${pending}{${spsSel}, topic!="macro.email"}) > bool 0 or vector(0)'')
          ];
          thresholds = {
            critical = 1;
            below = true;
          };
          noValue = "0";
          w = 4;
          status = rustMetrics;
        }
        {
          title = "Search indexer reports no email backlog readings";
          kind = "stat";
          targets = [
            (l.prom "readings" ''count(${pending}{${spsSel}, topic="macro.email"}) > bool 0 or vector(0)'')
          ];
          thresholds = {
            critical = 1;
            below = true;
          };
          noValue = "0";
          w = 4;
          status = rustMetrics;
        }
      ];
    }
    {
      title = "Probe monitor windows";
      panels = [
        {
          title = "Search shows changes late end to end";
          kind = "bars";
          targets = [
            (l.prom "{{entity_type}}" (
              inc "15m" "entity_type" rounds ''${probeSel}, operation!="crowded_prefix", outcome="late"''
            ))
          ];
          thresholds.critical = 3;
          links = [ probeTraces ];
          status = predicted;
        }
        {
          title = "Search never showed probe changes";
          kind = "bars";
          targets = [
            (l.prom "{{entity_type}}" (
              inc "30m" "entity_type" rounds ''${probeSel}, operation!="crowded_prefix", outcome="unseen"''
            ))
          ];
          thresholds.critical = 2;
          status = predicted;
        }
        {
          title = "Search content prefix search drops matches";
          kind = "bars";
          targets = [
            (l.prom "{{entity_type}}" (
              inc "30m" "entity_type" rounds ''${probeSel}, operation="crowded_prefix", outcome="unseen"''
            ))
          ];
          thresholds.critical = 2;
          status = predicted;
        }
        {
          title = "Search freshness probe cannot write or search";
          unit = "percentunit";
          targets = [
            (l.prom "{{entity_type}} {{operation}}" "${
              inc "15m" "entity_type, operation" rounds
                ''${probeSel}, outcome!~"seen|late|unseen|fixture_missing"''
            } / ${inc "15m" "entity_type, operation" rounds ''${probeSel}, outcome!="fixture_missing"''}")
          ];
          thresholds.critical = 0.5;
          status = predicted;
        }
        {
          title = "Search freshness probe reports no rounds";
          kind = "bars";
          targets = [ (l.prom "{{entity_type}}" (inc "10m" "entity_type" rounds probeSel)) ];
          thresholds = {
            critical = 1;
            below = true;
          };
          status = predicted;
        }
      ];
    }
    {
      title = "End to end";
      panels = [
        {
          title = "Seconds until search showed a probe change, by entity type";
          unit = "s";
          targets = [
            (l.prom "{{entity_type}}" "histogram_quantile(1, sum by (le, entity_type) (rate(search_freshness_probe_seconds_bucket{${probeSel}}[$__rate_interval])))")
          ];
          status = predicted;
        }
        {
          title = "Seconds until search showed a probe change, by operation";
          unit = "s";
          targets = [
            (l.prom "{{entity_type}} {{operation}}" "histogram_quantile(1, sum by (le, entity_type, operation) (rate(search_freshness_probe_seconds_bucket{${probeSel}}[$__rate_interval])))")
          ];
          status = predicted;
        }
        {
          title = "Probe rounds by outcome";
          kind = "bars";
          targets = [
            (l.prom "{{entity_type}} {{outcome}}" (
              inc "$__rate_interval" "entity_type, outcome" rounds probeSel
            ))
          ];
          status = predicted;
        }
      ];
    }
    {
      title = "Behind";
      panels = [
        {
          title = "Oldest unprocessed record by entity type (s)";
          unit = "s";
          targets = [ (l.prom "{{entity_type}}" "max by (entity_type) (${pending}{${spsSel}}) / 1000") ];
          w = 6;
          status = rustMetrics;
        }
        {
          title = "Partitions furthest behind now (s)";
          kind = "ranked";
          unit = "s";
          targets = [
            (l.promInstant "{{topic}} [{{partition}}]" "sort_desc(topk(10, max by (topic, partition) (${pending}{${spsSel}}) / 1000))")
          ];
          w = 6;
          status = rustMetrics;
        }
        {
          title = "Longest lag of an indexed event by entity type (s)";
          unit = "ms";
          targets = [
            (l.prom "{{entity_type}}" ''histogram_quantile(1, sum by (le, entity_type) (rate(${lag}_bucket{${spsSel}, outcome="indexed"}[$__rate_interval])))'')
          ];
          w = 6;
          status = rustMetrics // {
            fidelity = "approx";
            note = "The top bucket's bound for Datadog's exact max. ${rustMetrics.note}";
          };
        }
        {
          title = "Longest lag of an indexed email event by event type (s)";
          unit = "ms";
          targets = [
            (l.prom "{{event_type}}" ''histogram_quantile(1, sum by (le, event_type) (rate(${lag}_bucket{${spsSel}, outcome="indexed", entity_type="email"}[$__rate_interval])))'')
          ];
          w = 6;
          status = rustMetrics // {
            fidelity = "approx";
            note = "The top bucket's bound for Datadog's exact max. ${rustMetrics.note}";
          };
        }
      ];
    }
    {
      title = "Processed and lost";
      panels = [
        {
          title = "Events processed by outcome";
          kind = "bars";
          targets = [ (l.prom "{{outcome}}" (inc "$__rate_interval" "outcome" "${lag}_count" spsSel)) ];
          status = rustMetrics;
        }
        {
          title = "Failed bulk items by entity type, failure and outcome";
          kind = "bars";
          targets = [
            (l.prom "{{entity_type}} {{failure}} {{outcome}}" (
              inc "$__rate_interval" "entity_type, failure, outcome" "search_index_failed_bulk_items_total" spsSel
            ))
          ];
          status = predicted;
        }
        {
          title = "Dropped events by entity type";
          kind = "bars";
          targets = [
            (l.prom "{{entity_type}} {{failure}}" (
              inc "$__rate_interval" "entity_type, failure" "search_index_dropped_events_total" spsSel
            ))
          ];
          status = rustMetrics;
        }
        {
          title = "Offset resets by topic";
          kind = "bars";
          targets = [
            (l.prom "{{topic}}" (inc "$__rate_interval" "topic" "kafka_consumer_offset_resets_total" spsSel))
          ];
          w = 12;
          status = predicted;
        }
        {
          title = "Failed publishes by service and topic";
          kind = "bars";
          targets = [
            (l.prom "{{job}} {{topic}} {{outcome}}" (
              inc "$__rate_interval" "job, topic, outcome" "event_broker_publishes_total"
                ''deployment_environment="$env", outcome!="published"''
            ))
          ];
          w = 12;
          status = rustMetrics;
        }
      ];
    }
    {
      title = "Published";
      panels = [
        {
          title = "Email events published by event type";
          kind = "bars";
          targets = [
            (l.prom "{{event_type}}" (
              inc "$__rate_interval" "event_type" "event_broker_publishes_total"
                ''deployment_environment="$env", topic="macro.email", outcome="published"''
            ))
          ];
          w = 12;
          status = rustMetrics;
        }
        {
          title = "Events published by topic";
          kind = "bars";
          targets = [
            (l.prom "{{topic}}" (
              inc "$__rate_interval" "topic" "event_broker_publishes_total"
                ''deployment_environment="$env", outcome="published"''
            ))
          ];
          w = 12;
          status = rustMetrics;
        }
      ];
    }
  ];
}
