# Telemetry limits: who pushed the observability cluster into a limit. Each
# of its limit alerts (infra/k8s/observability/cluster/modules/grafana.nix and
# forgejo.nix) links the panel here that names the offender, so a cause is
# confirmed from Grafana alone:
#
# - Mimir's series limits (per_user_series_limit, per_metric_series_limit):
#   active and refused series by the series' `job`, from Mimir's cost
#   attribution tracker `by-job` (modules/backends/mimir.nix; the label is
#   `attributed_job`, as the scrape sets `job` to Mimir's own), then a job's
#   largest metrics.
# - Remote-write failures (alloy-sampler, ingest, node Alloy): failed samples
#   by pod, component and endpoint, and Mimir's error ID (err-mimir-*) from
#   the writers' own logs.
# - Loki's limits (rate_limited, per_stream_rate_limit, stream_limit): bytes
#   refused by reason and tenant, and the streams Loki names in its
#   write-failure log.
# - Forgejo runner waits: jobs waiting per runner backend (KEDA ScaledJob).
#
# Only opaque labels are shown: jobs, metric names, stream labels, pods.
{ lib }:
let
  l = import ./apm/lib.nix { inherit lib; };
  inherit (l)
    loki
    target
    series
    stacked
    table
    split
    at
    whole
    ;

  uid = "telemetry-limits";

  mimir = ''job="observability/mimir"'';
  byJob = ''${mimir},tracker="by-job"'';
  activeByJob = "max by (attributed_job) (cortex_ingester_attributed_active_series{${byJob}})";
  refusedByJob = "cortex_discarded_attributed_samples_total{${byJob}}";

  # Forgejo's runner backends: KEDA ScaledJob -> the container that runs a
  # job in its pods (modules/forgejo-runners/runners.nix).
  kedaJob = "keda/keda-operator";
  backends = {
    forgejo-runner = "runner";
    forgejo-runner-namespace = "launcher";
  };
  kedaJobs = ''max by (scaledObject) (keda_scaler_metrics_value{job="${kedaJob}",namespace="forgejo-runners",scaledObject=~"${lib.concatStringsSep "|" (lib.attrNames backends)}",type="scaledjob"})'';
  # cAdvisor sees a container only once it runs: a Pending pod isn't counted.
  runningPods =
    lib.foldl'
      (
        inner: scaledObject:
        ''label_replace(${inner}, "scaledObject", "${scaledObject}", "container", "${backends.${scaledObject}}")''
      )
      ''container_start_time_seconds{job="cadvisor",namespace="forgejo-runners",container=~"${lib.concatStringsSep "|" (lib.attrValues backends)}"}''
      (lib.attrNames backends);
  runnerPods = "count by (scaledObject) (${runningPods})";
  # Jobs KEDA sees waiting or running, less the runner pods running: the jobs
  # waiting for a runner, per backend.
  runnerJobsWaiting = "${kedaJobs} - on (scaledObject) (${runnerPods} or 0 * ${kedaJobs})";

  lokiTarget =
    refId: legendFormat: expr:
    target refId legendFormat expr // { datasource = loki; };
  onLoki =
    panel:
    lib.recursiveUpdate panel {
      datasource = loki;
      fieldConfig.defaults.custom.showPoints = "always";
    };
  logs = title: description: expr: {
    type = "logs";
    datasource = loki;
    inherit title description;
    targets = [ (lokiTarget "A" "" expr) ];
    options = {
      showTime = true;
      wrapLogMessage = true;
      sortOrder = "Descending";
      enableLogDetails = true;
    };
  };

  # Alloy (ingest, the samplers, the node collectors) logs each batch Mimir
  # refused with Mimir's answer, whose error ID names the limit.
  alloyRefusals = ''{app="alloy"} |= "non-recoverable error"'';
  # Loki's write-failure log (`limited_log_push_errors`, on by default, at
  # most about 1 KB/s per pod) names the stream over its rate limit. The CRI
  # stage already sets a `stream` label (stdout/stderr), hence `limited`.
  lokiStreamLimited = ''{namespace="observability", app="loki"} |= "Per stream rate limit exceeded" | logfmt | line_format "{{.details}}" | regexp "for stream '(?P<limited>[^']*)'"'';

  titles = {
    mimirSeries = "Mimir series per ingester against the tenant limit";
    mimirRefusedByJob = "Samples Mimir refused, by job and reason";
    mimirRefusedByReason = "Samples Mimir refused, by reason and tenant";
    mimirActiveByJob = "Active series by job (top 15)";
    mimirJobs = "Jobs by active series";
    mimirJobMetrics = "Largest metrics of job $job";
    remoteWriteFailed = "Samples that failed remote write, by pod, component and endpoint";
    remoteWriteErrors = "Mimir's refusals, by writer and error ID";
    remoteWriteLog = "Refused remote writes";
    lokiRefused = "Log bytes Loki refused, by reason and tenant";
    lokiStreams = "Streams Loki rate-limited";
    lokiStreamsLog = "Loki's per-stream rate-limit log";
    lokiBusiest = "Busiest log streams";
    runnersWaiting = "Jobs waiting for a runner, by backend";
    runnersSeen = "Jobs KEDA sees and runner pods running, by backend";
    runnersErrors = "KEDA scaler errors, by backend";
  };

  rows = [
    {
      title = "Mimir: series limits (per_user_series_limit, per_metric_series_limit)";
      lines = [
        (split 9 [
          (series titles.mimirSeries
            "In-memory series of the tenant on each ingester and the ingester's local limit (max_global_series_per_user, modules/backends/mimir.nix). Every ingester holds every series (replication 3), so the lines are near each other; new series are refused (per_user_series_limit) when one reaches the limit."
            "short"
            [
              (target "A" "{{pod}}"
                "sum by (pod) (cortex_ingester_memory_series_created_total{${mimir}} - cortex_ingester_memory_series_removed_total{${mimir}})"
              )
              (target "B" "limit"
                ''min(cortex_ingester_local_limits{${mimir},limit="max_global_series_per_user"})''
              )
            ]
          )
          (stacked titles.mimirRefusedByJob
            "Samples per second Mimir refused, by the `job` label of the series refused (cost attribution tracker by-job) and reason. Each ingester that refuses a sample counts it, so a series limit counts each sample up to three times. __overflow__: more jobs than max_cost_attribution_cardinality; __missing__: series without a job."
            "short"
            [
              (target "A" "{{attributed_job}} {{reason}}"
                "sum by (attributed_job, reason) (rate(${refusedByJob}[$__rate_interval]))"
              )
            ]
          )
          (stacked titles.mimirRefusedByReason
            "Samples per second Mimir refused, by reason and tenant (`user`; one tenant, anonymous). The same as the Mimir discarding alert counts."
            "short"
            [
              (target "A" "{{reason}} ({{user}})"
                "sum by (reason, user) (rate(cortex_discarded_samples_total{${mimir}}[$__rate_interval]))"
              )
            ]
          )
        ])
        (split 10 [
          (series titles.mimirActiveByJob
            "Active series (written in the last 20 minutes) by the series' `job`: the largest jobs per step. Highest ingester's count; every ingester holds every series."
            "short"
            [ (target "A" "{{attributed_job}}" "topk(15, ${activeByJob})") ]
          )
          (table {
            title = titles.mimirJobs;
            description = "Every job's active series at the end of the range, how many it gained over the range, and the samples Mimir refused from it over the range. A job that grew just before a series limit alert is the likely cause; pick it in `job` above to see its metrics.";
            key = [ "attributed_job" ];
            sortBy = "Active series";
            columns = [
              {
                refId = "A";
                title = "Active series";
                unit = "short";
                expr = activeByJob;
              }
              {
                refId = "B";
                title = "Gained over range";
                unit = "short";
                expr = "${activeByJob} - (${activeByJob} offset $__range)";
              }
              {
                refId = "C";
                title = "Samples refused";
                unit = "short";
                expr = "sum by (attributed_job) (increase(${refusedByJob}[$__range]))";
              }
            ];
          })
        ])
        (whole 10 (table {
          title = titles.mimirJobMetrics;
          description = "Series of each metric of the job picked in `job`, at the end of the range: a metric near max_global_series_per_metric (50,000) is refused with per_metric_series_limit, and one with a free-text label is usually the job's growth.";
          key = [ "__name__" ];
          sortBy = "Series";
          columns = [
            {
              refId = "A";
              title = "Series";
              unit = "short";
              expr = ''topk(25, count by (__name__) ({job="$job"}))'';
            }
          ];
        }))
      ];
    }
    {
      title = "Remote write to Mimir (alloy-sampler, ingest, node collectors)";
      lines = [
        (split 9 [
          (stacked titles.remoteWriteFailed
            "Samples and histograms per second each Alloy pod's prometheus.remote_write component gave up on (Mimir refused them, or retries ran out), by endpoint (url). alloy-sampler-* pods' prometheus.remote_write.mimir carries the span metrics."
            "short"
            [
              (target "A" "{{pod}} {{component_id}} {{url}}"
                ''sum by (pod, component_id, url) (rate({__name__=~"prometheus_remote_storage_(samples|histograms)_failed_total",job="observability/alloy"}[$__rate_interval]))''
              )
            ]
          )
          (onLoki (
            stacked titles.remoteWriteErrors
              "Batches each Alloy pod logged as refused by Mimir, by component and Mimir's error ID: err-mimir-max-series-per-user is per_user_series_limit, err-mimir-max-series-per-metric per_metric_series_limit, err-mimir-sample-out-of-order and err-mimir-exemplar-* a sender's samples. The log below has the full answer."
              "short"
              [
                (lokiTarget "A" "{{pod}} {{component_id}} {{reason}}"
                  "sum by (pod, component_id, reason) (count_over_time(${alloyRefusals} | logfmt | regexp `(?P<reason>err-mimir-[a-z0-9-]+)` [$__auto]))"
                )
              ]
          ))
        ])
        (whole 9 (
          logs titles.remoteWriteLog
            "Each batch an Alloy remote write gave up on, with Mimir's answer: the limit and, for most errors, the series it refused."
            alloyRefusals
        ))
      ];
    }
    {
      title = "Loki: log limits (rate_limited, per_stream_rate_limit, stream_limit)";
      lines = [
        (split 9 [
          (stacked titles.lokiRefused
            "Bytes per second Loki refused, by reason and tenant (one tenant, fake). rate_limited is the tenant's ingestion_rate_mb; per_stream_rate_limit one stream over 6 MB/s (nixos/backend-config.nix); the panel beside names the stream. Each replica that refuses a line counts it."
            "Bps"
            [
              (target "A" "{{reason}} ({{tenant}})"
                ''sum by (reason, tenant) (rate(loki_discarded_bytes_total{job="observability/loki"}[$__rate_interval]))''
              )
            ]
          )
          (onLoki (
            stacked titles.lokiStreams
              "Lines of Loki's write-failure log naming each stream over per_stream_rate_limit, per step. Loki rate-limits that log, so this ranks streams rather than counting what was refused."
              "short"
              [
                (lokiTarget "A" "{{limited}}" "sum by (limited) (count_over_time(${lokiStreamLimited} [$__auto]))")
              ]
          ))
        ])
        (whole 8 (
          logs titles.lokiStreamsLog
            "Loki's write-failure lines for per_stream_rate_limit: the stream's labels, the limit and the bytes refused."
            ''{namespace="observability", app="loki"} |= "Per stream rate limit exceeded"''
        ))
      ];
    }
    {
      title = "Loki: busiest streams (reads every log line in the range; open on a short range)";
      collapsed = true;
      lines = [
        (whole 10 (
          onLoki (
            series titles.lokiBusiest
              "Bytes per second of the 15 busiest streams, by service, environment and, for pod logs, namespace and container. Our services send one stream per environment, so a service near 6 MB/s here is near per_stream_rate_limit; the sum of all is what rate_limited compares with ingestion_rate_mb. This reads every line in the range: keep the range to an hour or two around the alert."
              "Bps"
              [
                (
                  lokiTarget "A" "{{service_name}} {{deployment_environment}} {{namespace}} {{container}}"
                    ''topk(15, sum by (service_name, deployment_environment, namespace, container) (bytes_rate({service_name=~".+"} [$__auto])))''
                  // {
                    interval = "1m";
                  }
                )
              ]
          )
          // {
            maxDataPoints = 120;
          }
        ))
      ];
    }
    {
      title = "Forgejo runners";
      lines = [
        (split 8 [
          (series titles.runnersWaiting
            "Jobs KEDA sees waiting or running less runner pods running, per ScaledJob: forgejo-runner takes the cluster's labels (macro.forgejoRunners.labels), forgejo-runner-namespace the Namespace labels (namespaceCloud.labels). Above 0 for long: that backend can't start pods (ci node group at its maximum, pods Pending or failing)."
            "short"
            [ (target "A" "{{scaledObject}}" runnerJobsWaiting) ]
          )
          (series titles.runnersSeen
            "Jobs KEDA reads from Forgejo per ScaledJob (waiting and running) and runner containers running for it (cAdvisor; a Pending pod isn't counted)."
            "short"
            [
              (target "A" "{{scaledObject}} jobs" kedaJobs)
              (target "B" "{{scaledObject}} pods" runnerPods)
            ]
          )
          (series titles.runnersErrors
            "Times per step KEDA failed to read a ScaledJob's queue from Forgejo: no runners start for it while this is above 0."
            "short"
            [
              (target "A" "{{scaledObject}}"
                ''sum by (scaledObject) (increase(keda_scaler_errors_total{job="${kedaJob}",namespace="forgejo-runners"}[$__rate_interval]))''
              )
            ]
          )
        ])
      ];
    }
  ];

  panels = l.layout rows;
  allPanels = lib.concatMap (p: [ p ] ++ (p.panels or [ ])) panels;
  panelId =
    title:
    let
      found = lib.filter (p: p.title == title) allPanels;
    in
    assert lib.assertMsg (lib.length found == 1) "telemetry-limits: no single panel titled ${title}";
    (lib.head found).id;

  dashboard = {
    inherit uid panels;
    title = "Telemetry limits";
    schemaVersion = 39;
    version = 1;
    editable = false;
    tags = [
      "macro"
      "observability"
    ];
    timezone = "browser";
    refresh = "1m";
    time = {
      from = "now-6h";
      to = "now";
    };
    description = "Who pushed the observability cluster into a limit: Mimir series and refused samples by job, remote-write failures by writer and error, Loki refusals by reason and stream, Forgejo runner waits by backend.";
    templating.list = [
      (
        l.queryVariable "job" "Job (for its largest metrics)"
          "label_values(cortex_ingester_attributed_active_series{${byJob}}, attributed_job)"
        // {
          sort = 0;
        }
      )
    ];
  };
in
{
  inherit dashboard runnerJobsWaiting;
  # Alert annotations that link `titles.<name>`'s panel: Grafana's panel link
  # in the rule view, and `panel_url`, which the Macro Alerts relay and
  # GoAlert show (alerting.nix does the same for prod alerts).
  panelAnnotations =
    name:
    let
      id = toString (panelId titles.${name});
    in
    {
      panel_url = ''{{ reReplaceAll "/$" "" externalURL }}/d/${uid}?viewPanel=${id}'';
      __dashboardUid__ = uid;
      __panelId__ = id;
    };
}
