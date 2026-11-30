# infra/stacks/monitoring/monitors/search-freshness.ts
#
# None of these monitors is deployed to Datadog. The backlog readings also
# reach CloudWatch: search-processing-service publishes each task's oldest
# pending record per lane (`Macro/SearchProcessing OldestPendingSeconds`,
# `Lane` live or email) for its autoscaling, so the backlog and silence rules
# read prod there today. The other rules read the services' OpenTelemetry
# metrics in Mimir, which have no prod series until those services send their
# metrics to the cluster (their Rust entrypoint exports traces only there).
{ q, appMetrics, ... }:
let
  lane =
    name:
    q.cloudwatch {
      namespace = "Macro/SearchProcessing";
      metricName = "OldestPendingSeconds";
      dimensions = {
        Environment = [ "prod" ];
        Lane = [ name ];
      };
      statistic = "Maximum";
    };
  # Events counted by a cumulative counter in `range`: the sum of its
  # one-minute steps (the services export every minute), each the reading
  # less the one a minute before, or the whole reading where there is none
  # before (a task's first event creates its series) or it went down (the
  # task restarted from 0). A series that stops within the range keeps its
  # steps until then. Not `increase()`, which extrapolates to the range and
  # drops the events up to a series' first reading, so it reads 0 for a
  # task's first events; like it, a restart loses the events between the
  # last reading and the restart.
  counted =
    selector: range:
    "(sum_over_time((((${selector} - ${selector} offset 1m) >= 0) or ${selector})[${range}:1m]))";
  dropped = ''search_index_dropped_events_total{deployment_environment="prod"}'';
  failedItems = ''search_index_failed_bulk_items_total{deployment_environment="prod"}'';
  resets = ''kafka_consumer_offset_resets_total{deployment_environment="prod", job=~"search[-_]processing.*"}'';
  rounds = filter: ''search_freshness_probe_rounds_total{deployment_environment="prod"${filter}}'';
  rotation = '', operation!="crowded_prefix"'';
  inMimir = service: " No data until ${service} sends its metrics to the cluster: ${appMetrics}";
  probeInMimir =
    inMimir "search-freshness-probe"
    + " The probe doesn't run in prod yet either (`PROBE_RUNS_IN_PROD` in the Datadog source).";
  laneOnly = "CloudWatch's reading has the lane only, not Datadog's";
  monitor =
    attrs:
    {
      datadogId = null;
      route = "notify";
      environment = "prod";
      service = "search-processing-service";
    }
    // attrs;
  silent =
    which: name:
    monitor {
      monitor = "search-${which}";
      inherit name;
      inputs = [
        {
          id = "readings";
          reducer = "count";
          query = lane (if which == "indexer-silent" then "live" else "email");
        }
      ];
      window = 600;
      comparator = "<";
      critical = 1;
      noData = "Alerting";
      translation = "Datadog alerts on no data for 10 minutes (its threshold, below 0, never holds); this counts the lane's CloudWatch readings in 10 minutes and fires on none, or when CloudWatch returns no series. Every task publishes a reading for each lane it owns partitions in, so a stopped lane has none.";
    };
in
{
  source = "monitors/search-freshness.ts";
  interval = "1m";
  monitors = [
    (monitor {
      monitor = "search-live-backlog";
      name = "[PROD] Search indexing behind on live changes";
      inputs = [
        {
          id = "seconds";
          reducer = "min";
          query = lane "live";
        }
      ];
      window = 300;
      comparator = ">";
      critical = 60;
      warning = 30;
      noData = "KeepLast";
      translation = "The live lane's oldest pending record, its per-minute maximum over tasks, at its lowest over 5 minutes. ${laneOnly} `entity_type`, so one rule covers every live topic, as one alert. Its lowest of the per-minute worst is at least each entity type's lowest, so it fires whenever Datadog's rule would for an entity type; it also fires when no one entity type stays behind for the 5 minutes but some entity type is behind each minute, which Datadog's doesn't.";
    })
    (monitor {
      monitor = "search-email-backlog";
      name = "[PROD] Search indexing of email far behind";
      inputs = [
        {
          id = "seconds";
          reducer = "min";
          query = lane "email";
        }
      ];
      value = "$seconds / 3600";
      window = 900;
      comparator = ">";
      critical = 24;
      warning = 6;
      noData = "KeepLast";
      translation = "The email lane's oldest pending record in hours, its per-minute maximum over tasks, at its lowest over 15 minutes: Datadog's query on macro.email, whose only topic is the email lane.";
    })
    (monitor {
      monitor = "search-email-near-retention";
      name = "[PROD] Search email backlog within a day of Kafka retention";
      inputs = [
        {
          id = "seconds";
          reducer = "max";
          query = lane "email";
        }
      ];
      value = "$seconds / 86400";
      window = 300;
      comparator = ">";
      critical = 6;
      warning = 5;
      noData = "KeepLast";
      translation = "The email lane's oldest pending record in days, at its highest over 5 minutes, as Datadog's query on macro.email.";
    })
    (monitor {
      monitor = "search-near-retention";
      name = "[PROD] Search backlog within a day of Kafka retention";
      inputs = [
        {
          id = "seconds";
          reducer = "max";
          query = lane "live";
        }
      ];
      value = "$seconds / 86400";
      window = 300;
      comparator = ">";
      critical = 6;
      warning = 5;
      noData = "KeepLast";
      translation = "The live lane's oldest pending record in days, at its highest over 5 minutes. ${laneOnly} `topic`, so it fires as one alert when Datadog's worst topic would.";
    })
    (silent "indexer-silent" "[PROD] Search indexer reports no live backlog readings")
    (silent "email-indexer-silent" "[PROD] Search indexer reports no email backlog readings")
    (monitor {
      monitor = "search-dropped-events";
      name = "[PROD] Search events committed without reaching the index";
      inputs = [
        {
          id = "events";
          query = q.prometheus "sum by (entity_type) ${counted dropped "15m"}";
        }
      ];
      window = 900;
      comparator = ">";
      critical = 0;
      translation = "The counter's events in 15 minutes per `entity_type`.${inMimir "search-processing-service"}";
    })
    (monitor {
      monitor = "search-offset-reset";
      name = "[PROD] Search indexer reset a Kafka position after an error";
      inputs = [
        {
          id = "resets";
          query = q.prometheus "sum by (topic) ${counted resets "10m"}";
        }
      ];
      window = 600;
      comparator = ">";
      critical = 0;
      translation = "The counter's resets in 10 minutes per `topic`, from search-processing-service's consumers (every consumer records it; `job` is the service).${inMimir "search-processing-service"}";
    })
    (monitor {
      monitor = "search-failed-bulk-items";
      name = "[PROD] Search bulk index writes keep failing items";
      inputs = [
        {
          id = "items";
          # Each five-minute bucket's items; a group fires when all six of
          # the half hour have some.
          query =
            let
              buckets = "(sum by (entity_type, failure) ${counted failedItems "5m"})[30m:5m]";
            in
            q.prometheus "min_over_time(${buckets}) and on (entity_type, failure) count_over_time(${buckets}) == 6";
        }
      ];
      window = 1800;
      delay = 420;
      comparator = ">";
      critical = 0;
      translation = "Failed items per five-minute bucket per `entity_type` and `failure`, at their fewest over the half hour, 7 minutes late as Datadog evaluates it. A bucket without a reading counts as none, as Datadog's `default_zero` does: a group needs all six.${inMimir "search-processing-service"}";
    })
    (monitor {
      monitor = "search-probe-late";
      name = "[PROD] Search shows changes late end to end";
      service = "search-freshness-probe";
      inputs = [
        {
          id = "rounds";
          query = q.prometheus "sum by (entity_type) ${counted (rounds ''${rotation}, outcome="late"'') "15m"}";
        }
      ];
      window = 900;
      comparator = ">=";
      critical = 3;
      translation = "Late rotation rounds in 15 minutes per `entity_type`.${probeInMimir}";
    })
    (monitor {
      monitor = "search-probe-unseen";
      name = "[PROD] Search never showed probe changes";
      service = "search-freshness-probe";
      inputs = [
        {
          id = "rounds";
          query = q.prometheus "sum by (entity_type) ${counted (rounds ''${rotation}, outcome="unseen"'') "30m"}";
        }
      ];
      window = 1800;
      comparator = ">=";
      critical = 2;
      translation = "Unseen rotation rounds in 30 minutes per `entity_type`.${probeInMimir}";
    })
    (monitor {
      monitor = "search-probe-prefix-unseen";
      name = "[PROD] Search content prefix search drops matches";
      service = "search-freshness-probe";
      inputs = [
        {
          id = "rounds";
          query = q.prometheus "sum by (entity_type) ${counted (rounds '', operation="crowded_prefix", outcome="unseen"'') "30m"}";
        }
      ];
      window = 1800;
      comparator = ">=";
      critical = 2;
      translation = "Unseen crowded-prefix rounds in 30 minutes per `entity_type`.${probeInMimir}";
    })
    (monitor {
      monitor = "search-probe-failing";
      name = "[PROD] Search freshness probe cannot write or search";
      service = "search-freshness-probe";
      inputs = [
        {
          id = "share";
          query = q.prometheus "sum by (entity_type, operation) ${counted (rounds '', outcome!~"seen|late|unseen|fixture_missing"'') "15m"} / sum by (entity_type, operation) ${counted (rounds '', outcome!="fixture_missing"'') "15m"}";
        }
      ];
      window = 900;
      comparator = ">";
      critical = 0.5;
      translation = "Failed rounds' share of the probed ones in 15 minutes per `entity_type` and `operation`.${probeInMimir}";
    })
  ];
}
