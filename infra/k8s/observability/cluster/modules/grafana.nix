# Grafana: two replicas on the RDS Postgres the AWS layer creates, with HA
# alerting between them (Alertmanager gossip over a headless Service, so one
# notification goes out, not two). It provisions exactly what the host's
# Grafana does, from infra/stacks/observability/nixos/grafana-provisioning:
# the same datasource UIDs (`prometheus` is Mimir here), dashboards, alert
# rules and contact points. Login is the host's Google OAuth with its admin
# mapping (nixos/grafana.nix).
#
# Notifications: until the switch only the host's Grafana notified. With
# `macro.grafana.notify = false` every route but the watchdog's is muted, so
# rules evaluate and show state here, but nothing reaches GoAlert, SNS or
# anyone. The switch set it to true, as prod has it now.
#
# Watchdog: an always-firing rule whose only receiver is a GoAlert heartbeat
# monitor, pinged every two minutes (a repeat waits for the next 1m group
# tick). If this Grafana, its alerting or its path to GoAlert dies, the
# heartbeat expires and GoAlert pages. It is live in both modes; the
# monitor's ID is `goalert_cluster_heartbeat_id` in the secret.
{
  charts,
  config,
  lib,
  ...
}:
let
  cfg = config.macro.grafana;
  cluster = config.macro.cluster;
  namespace = "observability";
  workload = import ./lib/workload.nix { inherit lib; };
  host = ../../../../stacks/observability/nixos;

  selector = {
    "app.kubernetes.io/name" = "grafana";
    "app.kubernetes.io/instance" = "grafana";
  };

  provisioning = import "${host}/grafana-provisioning" {
    inherit lib;
    inherit (cfg) goalertUrl;
    datasourceUrls = config.macro.edge.datasourceUrls;
  };
  # The dashboard whose panels name who reached a limit; `panel` links one.
  limits = import "${host}/grafana-provisioning/telemetry-limits.nix" { inherit lib; };

  # Alerting: the shared documents plus the watchdog, with the routing
  # muted unless `notify`.
  watchdog = {
    contactPoint = {
      orgId = 1;
      name = "GoAlert heartbeat";
      receivers = [
        {
          uid = "goalert-heartbeat";
          type = "webhook";
          # A heartbeat only needs the ping; a resolve would be another ping.
          disableResolveMessage = true;
          settings = {
            url = "${cfg.goalertUrl}/api/v2/heartbeat/$GOALERT_CLUSTER_HEARTBEAT_ID";
            httpMethod = "POST";
          };
        }
      ];
    };
    route = {
      receiver = watchdog.contactPoint.name;
      object_matchers = [
        [
          "watchdog"
          "="
          "true"
        ]
      ];
      group_by = [ "alertname" ];
      group_wait = "0s";
      group_interval = "1m";
      repeat_interval = "1m";
    };
    group = {
      orgId = 1;
      name = "Cluster watchdog";
      folder = "Macro";
      interval = "1m";
      rules = [
        {
          uid = "cluster-watchdog";
          title = "Watchdog (observability cluster)";
          # A constant: firing as long as rules are evaluated at all.
          condition = "A";
          data = [
            {
              refId = "A";
              datasourceUid = "__expr__";
              relativeTimeRange = {
                from = 0;
                to = 0;
              };
              model = {
                refId = "A";
                type = "math";
                expression = "1";
              };
            }
          ];
          for = "0s";
          noDataState = "Alerting";
          execErrState = "Alerting";
          isPaused = false;
          labels.watchdog = "true";
          annotations = {
            summary = "Always firing. GoAlert pages when its heartbeat stops.";
            description = "Pings the GoAlert heartbeat monitor for the cluster's Grafana every two minutes. If it stops, this Grafana's alerting or its path to GoAlert is down.";
          };
        }
      ];
    };
  };
  # A cluster rule that fires for each series of `expr` (an instant query)
  # above `threshold`, for `for`. Most count data the cluster lost or refused
  # in the last ten minutes; those counters appear only at the first loss, so
  # no data is normal. Critical without `pages`: GoAlert notify. `panel`
  # names the telemetry-limits panel that shows the offender.
  lossRule =
    {
      uid,
      title,
      expr,
      summary,
      description,
      threshold ? 0,
      for ? "5m",
      panel ? null,
    }:
    {
      inherit uid title;
      condition = "C";
      data = [
        {
          refId = "A";
          datasourceUid = "prometheus";
          relativeTimeRange = {
            from = 600;
            to = 0;
          };
          model = {
            refId = "A";
            inherit expr;
            instant = true;
          };
        }
        {
          refId = "B";
          datasourceUid = "__expr__";
          relativeTimeRange = {
            from = 0;
            to = 0;
          };
          model = {
            refId = "B";
            type = "reduce";
            expression = "A";
            reducer = "last";
          };
        }
        {
          refId = "C";
          datasourceUid = "__expr__";
          relativeTimeRange = {
            from = 0;
            to = 0;
          };
          model = {
            refId = "C";
            type = "math";
            expression = "$B > ${toString threshold}";
          };
        }
      ];
      inherit for;
      noDataState = "OK";
      execErrState = "Error";
      isPaused = false;
      labels = {
        severity = "critical";
        pages = "false";
      };
      annotations = {
        inherit summary description;
      }
      // lib.optionalAttrs (panel != null) (limits.panelAnnotations panel);
    };
  # A rule with no series yet (noDataState OK) still expands its
  # annotations, without $values.B: guard what can't take nil.
  lost = "{{ with $values.B }}{{ printf \"%.0f\" .Value }}{{ end }} in the last 10 minutes";
  share = "{{ with $values.B }}{{ humanizePercentage .Value }}{{ end }}";
  # Share rules divide by `(total > 0)`: a pod that sent nothing in the
  # window has no series instead of 0/0, whose NaN Grafana's threshold
  # counts as firing.
  # What the counters `sels` (one metric name each) gained in ten minutes,
  # per `by`: the sum of what each series gained in each 15 s step, half
  # the 30 s scrape interval, so each step sees at most one new scrape and a
  # series scraped once is still seen. increase() misses a counter's first
  # value, which is usually the whole of a first loss, and a reset to a
  # value at or above the old one. Each step, from the series' value now and
  # its last value before the step (`prev`, up to a day back, at `prevAt`),
  # in order:
  #   now in full, when now is from its pod's current process and `prev`
  #     from an earlier one (a restart under the same name, as StatefulSet
  #     pods keep theirs);
  #   now - prev, when that isn't negative: zero after a scrape gap with
  #     nothing lost;
  #   now in full otherwise: no `prev` (created at its first loss) or lower
  #     than it (a reset without a process start time).
  # Losses before and after a restart in the same ten minutes both count, and
  # a loss keeps counting for ten minutes after its pod is gone. Each
  # selector's series get their own `metric` label, so two metrics with the
  # same labels don't collide. ts_of_last_over_time is experimental in
  # Prometheus; Mimir runs it.
  lossesBy =
    by: sels:
    let
      started = ''max by (job, pod) (process_start_time_seconds{job=~"observability/(alloy|mimir|loki|tempo)"})'';
      sinceStart = "on (job, pod) group_left ${started}";
      gained =
        i: sel:
        let
          prev = "last_over_time(${sel}[1d] offset 15s)";
          prevAt = "ts_of_last_over_time(${sel}[1d] offset 15s)";
          restarted = "(${sel} and (timestamp(${sel}) >= ${sinceStart}) and (${prevAt} < ${sinceStart}))";
          step = "(${restarted} or ((${sel} - ${prev}) >= 0) or ${sel}) * 1";
        in
        ''label_replace(sum_over_time((${step})[10m:15s]), "metric", "${toString i}", "", "")'';
    in
    "sum by (${by}) (${lib.concatStringsSep " or " (lib.imap0 gained sels)})";
  # `name{labels}` for each name.
  selectors = labels: map (name: "${name}{${labels}}");

  # The cluster's own health. Critical without `pages`: GoAlert notify.
  clusterGroup = {
    orgId = 1;
    name = "Observability cluster";
    folder = "Macro";
    interval = "1m";
    rules = [
      {
        uid = "cluster-tempo-compaction-stalled";
        title = "Tempo compaction stalled (observability cluster)";
        condition = "C";
        data = [
          {
            refId = "A";
            datasourceUid = "prometheus";
            relativeTimeRange = {
              from = 600;
              to = 0;
            };
            model = {
              refId = "A";
              # The cluster's compactor only (the host's Tempo reported
              # under job "observability"). The counter disappears while no
              # compactor stays up long enough to be scraped; no series
              # counts as zero.
              expr = ''sum(increase(tempodb_compaction_blocks_total{job="observability/tempo",component="compactor"}[1h])) or vector(0)'';
              instant = true;
            };
          }
          {
            refId = "B";
            datasourceUid = "__expr__";
            relativeTimeRange = {
              from = 0;
              to = 0;
            };
            model = {
              refId = "B";
              type = "reduce";
              expression = "A";
              reducer = "last";
            };
          }
          {
            refId = "C";
            datasourceUid = "__expr__";
            relativeTimeRange = {
              from = 0;
              to = 0;
            };
            model = {
              refId = "C";
              type = "math";
              expression = "$B < 1";
            };
          }
        ];
        for = "1h";
        noDataState = "Alerting";
        execErrState = "Error";
        isPaused = false;
        labels = {
          severity = "critical";
          pages = "false";
        };
        annotations = {
          summary = "Tempo has compacted no blocks for two hours.";
          description = "Unmerged blocks pile up, retention stops deleting, and trace queries slow down and fail. Check the tempo-compactor pods (kubectl -n observability get pods -l app.kubernetes.io/component=compactor): restarts with OOMKilled mean they need more memory (modules/backends/tempo.nix).";
        };
      }
      (lossRule {
        uid = "cluster-mimir-discarding";
        title = "Mimir discarding samples (observability cluster)";
        # new-value-for-timestamp is the next rule's.
        expr = lossesBy "reason" [
          ''cortex_discarded_samples_total{job="observability/mimir",reason!="new-value-for-timestamp"}''
        ];
        summary = "Mimir discarded samples ({{ $labels.reason }}): ${lost}.";
        description = "per_user_series_limit and per_metric_series_limit: the tenant or one metric reached max_global_series_per_user or max_global_series_per_metric, and new series are refused (a label with free text, or rollout churn on top of prod). rate_limited: ingestion_rate or its burst. Limits are in modules/backends/mimir.nix. Who: the linked panel (Telemetry limits, \"Samples Mimir refused, by job and reason\") names the job whose samples were refused; \"Jobs by active series\" shows which job grew, and picking it in `job` lists its largest metrics. Other reasons are a sender's samples (out of order, too old, invalid labels).";
        panel = "mimirRefusedByJob";
      })
      (lossRule {
        uid = "cluster-mimir-duplicate-samples";
        title = "Mimir refusing many duplicate samples (observability cluster)";
        # A sender wrote one series twice for the same millisecond with two
        # values; Mimir keeps the first. Concurrent mj runs (tooling/mj) send
        # the host's "running" gauge with the same labels, so two that report
        # in the same millisecond collide: at most 13 in ten minutes, 18 in
        # the seven days to 2026-12-12, each one dashboard point. Above 100
        # is a sender duplicating series wholesale (two replicas of one
        # exporter, or a lost instance label).
        expr = lossesBy "reason" [
          ''cortex_discarded_samples_total{job="observability/mimir",reason="new-value-for-timestamp"}''
        ];
        threshold = 100;
        summary = "Mimir refused duplicate samples ({{ $labels.reason }}): ${lost}.";
        description = "A sender wrote the same series twice for one timestamp with different values and Mimir kept the first. Mimir's refusal names the series in the writer's log (alloy-ingest's prometheus.remote_write.local for OTLP metrics): find the sender whose series lack a label that tells its copies apart.";
        panel = "mimirRefusedByJob";
      })
      (lossRule {
        uid = "cluster-loki-discarding";
        title = "Loki discarding logs (observability cluster)";
        # Above 100: a sender's few lines older than its stream's newest
        # (too_far_behind) come every day or two, at most 7 in ten minutes
        # in the four days to 2026-11-30. Each of the three replicas that
        # refuses a line counts it, so this is up to three times the lines.
        expr = lossesBy "reason" [ ''loki_discarded_samples_total{job="observability/loki"}'' ];
        threshold = 100;
        summary = "Loki refused log lines ({{ $labels.reason }}): ${lost}, counting each replica that refused a line.";
        description = "rate_limited, per_stream_rate_limit and stream_limit are Loki's limits (modules/backends/loki.nix and the host's backend-config); other reasons are a sender's lines (too old, too long, out of order). Who: for per_stream_rate_limit the linked panel (Telemetry limits, \"Streams Loki rate-limited\") names the stream from Loki's write-failure log; for rate_limited, the collapsed \"Busiest log streams\" row ranks streams by bytes over the alert's hour.";
        panel = "lokiStreams";
      })
      (lossRule {
        uid = "cluster-tempo-discarding";
        title = "Tempo discarding spans (observability cluster)";
        # The size limits are the next rule's: dev senders reach them daily.
        expr = lossesBy "reason" [
          ''tempo_discarded_spans_total{job="observability/tempo",reason!~"trace_too_large.*"}''
        ];
        summary = "Tempo discarded spans ({{ $labels.reason }}): ${lost}.";
        description = "rate_limited: the distributors' ingestion rate; live_traces_exceeded: an ingester's live-trace limit (modules/backends/tempo.nix). Spans that reach Tempo were already sampled, so each lost span is part of a trace that was kept.";
      })
      (lossRule {
        uid = "cluster-tempo-oversized-traces";
        title = "Tempo discarding many spans of oversized traces (observability cluster)";
        # Dev senders' traces reach max_bytes_per_trace daily: in the four
        # days to 2026-11-30, at most about 168,000 spans in ten minutes at
        # ingest (trace_too_large) and compaction (trace_too_large_to_compact)
        # together. Above 200,000 is more than that.
        expr = lossesBy "job" [
          ''tempo_discarded_spans_total{job="observability/tempo",reason=~"trace_too_large.*"}''
        ];
        threshold = 200000;
        summary = "Tempo discarded spans of traces above max_bytes_per_trace: ${lost}.";
        description = "trace_too_large: the ingesters refused spans of a trace already past the per-trace limit (modules/backends/tempo.nix); the distributors count them. trace_too_large_to_compact: the compactor left a trace's spans past the limit out of the merged block, so they are gone. Find the service with TraceQL on large traces; raise the limit only if prod's traces are really that big.";
      })
      (lossRule {
        uid = "cluster-sampler-dropped-too-early";
        title = "Tail sampler dropping traces too early (observability cluster)";
        expr = lossesBy "pod" [
          ''otelcol_processor_tail_sampling_sampling_trace_dropped_too_early_total{job="observability/alloy"}''
        ];
        summary = "{{ $labels.pod }} dropped traces before deciding on them: ${lost}.";
        description = "The sampler held more traces than NUM_TRACES within DECISION_WAIT, so it evicted traces undecided (modules/sampler/default.nix). Raise NUM_TRACES with its memory, or add a replica.";
      })
      (lossRule {
        uid = "cluster-alloy-refusing";
        title = "Alloy refusing telemetry (observability cluster)";
        expr = lossesBy "pod" (
          selectors ''job="observability/alloy"'' [
            "otelcol_receiver_refused_spans_total"
            "otelcol_receiver_refused_log_records_total"
            "otelcol_receiver_refused_metric_points_total"
          ]
        );
        summary = "{{ $labels.pod }} refused spans, logs or metric points: ${lost}.";
        description = "Ingest or a sampler returned errors to its senders: its memory limiter is at its soft limit, or what it sends to stays down. Senders retry, then drop. Check the pod's memory and the alert on failed exports.";
      })
      (lossRule {
        uid = "cluster-alloy-export-failing";
        title = "Alloy failing to deliver telemetry (observability cluster)";
        # Three kinds of batch are left out, because a 400 for one bad item
        # fails the whole batch in Alloy's counts though the rest lands: the
        # samplers' remote write of span metrics (prometheus.remote_write
        # .mimir; Mimir refuses out-of-order exemplars), ingest's remote
        # write of OTLP metrics (prometheus.remote_write.local; Mimir refuses
        # one duplicate sample and counts its batch of hundreds failed) and
        # ingest's sends to Loki (Loki refuses a line too old). The rules
        # after this one watch them by the share of batches failed.
        expr = lossesBy "pod, component_id" (
          selectors ''job="observability/alloy"'' [
            "otelcol_exporter_send_failed_spans_total"
            "otelcol_exporter_send_failed_metric_points_total"
          ]
          ++ selectors ''job="observability/alloy",component_id!="otelcol.exporter.otlphttp.loki"'' [
            "otelcol_exporter_send_failed_log_records_total"
          ]
          ++ selectors ''job="observability/alloy"'' [
            "otelcol_exporter_enqueue_failed_spans_total"
            "otelcol_exporter_enqueue_failed_log_records_total"
            "otelcol_exporter_enqueue_failed_metric_points_total"
          ]
        );
        summary = "{{ $labels.pod }} failed to deliver through {{ $labels.component_id }}: ${lost}.";
        description = "Ingest to the samplers, Loki or Mimir, or a sampler to Tempo, gave up after its retries or found its queue full. A backend is down, refusing (see the discarding alerts) or out of reach from that pod's zone. For remote writes to Mimir the linked panel (Telemetry limits, \"Mimir's refusals, by writer and error ID\") gives Mimir's error ID per pod, and the log under it Mimir's full answer.";
        panel = "remoteWriteErrors";
      })
      (
        let
          rw = ''job="observability/alloy",component_id="prometheus.remote_write.mimir"'';
          sum = kind: "sum by (pod) (increase(prometheus_remote_storage_${kind}_total{${rw}}[10m]))";
        in
        lossRule {
          uid = "cluster-sampler-remote-write-rejected";
          title = "Sampler span-metric writes failing (observability cluster)";
          # The share of the samplers' span-metric samples and histograms in
          # batches Mimir failed. A batch with one out-of-order exemplar fails
          # whole though its samples land: up to 15% of them in the four days
          # to 2026-11-30. A write Mimir refuses outright fails them all.
          expr = "(${sum "samples_failed"} + ${sum "histograms_failed"}) / ((${sum "samples"} + ${sum "histograms"}) > 0)";
          threshold = 0.3;
          for = "15m";
          summary = "${share} of {{ $labels.pod }}'s span metrics were in failed writes to Mimir in the last 10 minutes.";
          description = "Mimir answered the sampler's remote write (prometheus.remote_write.mimir) with errors it won't retry, for more of it than out-of-order exemplars explain: a limit (see the Mimir discarding alert), labels it refuses, or a broken write path. The sampler drops those batches, so span-metric dashboards and SLOs have gaps. Why: the linked panel (Telemetry limits, \"Mimir's refusals, by writer and error ID\") gives Mimir's error ID per sampler pod (err-mimir-max-series-per-user: the series limit; then \"Samples Mimir refused, by job and reason\" names the job), and the log under it Mimir's full answer.";
          panel = "remoteWriteErrors";
        }
      )
      (
        let
          rw = ''job="observability/alloy",component_id="prometheus.remote_write.local"'';
          sum = kind: "sum by (pod) (increase(prometheus_remote_storage_${kind}_total{${rw}}[10m]))";
        in
        lossRule {
          uid = "cluster-ingest-remote-write-rejected";
          title = "Ingest's metric writes to Mimir failing (observability cluster)";
          # The share of ingest's OTLP metric samples and histograms in
          # batches Mimir failed. One duplicate sample (see the duplicate
          # samples rule) fails its batch whole though the rest lands: up to
          # 2% of a pod's samples in ten minutes in the week to 2026-12-12.
          # A series limit refused about 75% (2026-12-11).
          expr = "(${sum "samples_failed"} + ${sum "histograms_failed"}) / ((${sum "samples"} + ${sum "histograms"}) > 0)";
          threshold = 0.1;
          summary = "${share} of {{ $labels.pod }}'s metric samples were in failed writes to Mimir in the last 10 minutes.";
          description = "Mimir answered ingest's remote write (prometheus.remote_write.local, the OTLP metrics senders push) with errors it won't retry, for more than a stray duplicate sample explains: a limit (see the Mimir discarding alert), labels it refuses, or a broken write path; those batches are dropped. Why: the linked panel (Telemetry limits, \"Mimir's refusals, by writer and error ID\") gives Mimir's error ID per pod, and the log under it Mimir's full answer.";
          panel = "remoteWriteErrors";
        }
      )
      (
        let
          loki = ''job="observability/alloy",component_id="otelcol.exporter.otlphttp.loki"'';
          sum = kind: lossesBy "pod" [ "otelcol_exporter_${kind}_log_records_total{${loki}}" ];
        in
        lossRule {
          uid = "cluster-ingest-loki-sends-failing";
          title = "Ingest's log sends to Loki failing (observability cluster)";
          # The share of ingest's log records in batches that failed: Loki
          # unreachable past the retries, or refusing. A batch with one line
          # too old fails whole though the rest lands, which was under 0.01%
          # in the four days to 2026-11-30.
          expr = "${sum "send_failed"} / ((${sum "sent"} + ${sum "send_failed"}) > 0)";
          threshold = 0.1;
          summary = "${share} of {{ $labels.pod }}'s log records were in failed sends to Loki in the last 10 minutes.";
          description = "Ingest gave up sending those batches to Loki (otelcol.exporter.otlphttp.loki): Loki down or out of reach past the retries (those logs are lost), or answering 400 (Loki stored the rest of each batch, and its discarding alert counts what it refused).";
          panel = "lokiRefused";
        }
      )
    ]
    ++ (
      let
        newest = ''max by (pod, component_id) (prometheus_remote_storage_highest_timestamp_in_seconds{job="observability/alloy"})'';
        sent = ''max by (pod, component_id) (prometheus_remote_storage_queue_highest_sent_timestamp_seconds{job="observability/alloy"})'';
      in
      [
        (lossRule {
          uid = "cluster-alloy-remote-write-behind";
          title = "Alloy remote write falling behind (observability cluster)";
          # Normally under 40 s. The sent timestamp starts at 0 and moves on
          # a queue's first completed send, so a queue that hasn't sent yet
          # (a new pod) is left to the rule below rather than read as 56
          # years behind (2026-12-01, the CloudWatch publisher's first
          # minutes).
          expr = "${newest} - (${sent} > 0)";
          threshold = 300;
          summary = "{{ $labels.pod }}'s {{ $labels.component_id }} is {{ with $values.B }}{{ printf \"%.0f\" .Value }}{{ end }} s behind.";
          description = "The newest sample it sent to Mimir is more than five minutes older than the newest it has: it is retrying or its queue is backed up, and what it can't send in time is lost. For the samplers this is the span metrics.";
        })
        (lossRule {
          uid = "cluster-alloy-remote-write-never-sent";
          title = "Alloy remote write has sent nothing (observability cluster)";
          # A queue with samples whose first send hasn't completed. The
          # CloudWatch publisher stamps samples 10-15 minutes old, so a
          # healthy first send can take a few scrapes.
          expr = "${newest} > 0 and on (pod, component_id) ${sent} == 0";
          for = "15m";
          summary = "{{ $labels.pod }}'s {{ $labels.component_id }} has samples but hasn't completed a send to Mimir.";
          description = "Its queue's newest sent timestamp is still 0 after 15 minutes with samples: every send since the pod started is failing or retrying. Check the pod's remote_write errors.";
        })
      ]
    );
  };
  inherit (provisioning.alerting) muteAlways;
  rootPolicy = builtins.head provisioning.alerting.policies.policies;
  alerting = {
    "contact-points.yaml" = provisioning.alerting.contactPoints // {
      contactPoints = provisioning.alerting.contactPoints.contactPoints ++ [ watchdog.contactPoint ];
    };
    "mute-timings.yaml" = provisioning.alerting.muteTimings;
    "policies.yaml" = provisioning.alerting.policies // {
      policies = [
        (
          rootPolicy
          // {
            routes = [
              watchdog.route
            ]
            ++ (
              if cfg.notify then
                rootPolicy.routes
              else
                # Matches everything the watchdog didn't, and sends nothing.
                [
                  {
                    inherit (rootPolicy) receiver;
                    mute_time_intervals = [ muteAlways ];
                  }
                ]
            );
          }
        )
      ];
    };
    "rules.yaml" = provisioning.alerting.rules // {
      groups =
        provisioning.alerting.rules.groups
        ++ [
          watchdog.group
          clusterGroup
        ]
        ++ cfg.ruleGroups;
      # File provisioning keeps a rule that leaves `groups` until it is
      # deleted by uid.
      deleteRules =
        (provisioning.alerting.rules.deleteRules or [ ])
        ++ map (uid: {
          orgId = 1;
          inherit uid;
        }) cfg.deleteRuleUids;
    };
  };

  dashboardDir = name: "/etc/grafana/dashboards/${name}";
  dashboardConfigMap = name: "grafana-dashboards-${name}";
  dashboardProviders = {
    apiVersion = 1;
    providers = map (provider: {
      inherit (provider) name folder;
      orgId = 1;
      type = "file";
      disableDeletion = true;
      allowUiUpdates = false;
      options.path = dashboardDir provider.name;
    }) provisioning.dashboards;
  };

  # ConfigMaps the pods mount: name -> { mountPath, data }. One with `alsoFrom`
  # is mounted as a projected volume with those ConfigMaps' files beside its
  # own; theirs have no `mountPath`. A ConfigMap holds at most 1 MiB.
  toYaml = builtins.mapAttrs (_: builtins.toJSON);
  configMaps = {
    grafana-datasources = {
      mountPath = "/etc/grafana/provisioning/datasources";
      data."datasources.yaml" = builtins.toJSON provisioning.datasources;
    };
    grafana-alerting = {
      mountPath = "/etc/grafana/provisioning/alerting";
      data = toYaml alerting;
      alsoFrom = [ "grafana-alerting-slo" ];
    };
    grafana-alerting-slo.data."slo-rules.yaml" = builtins.toJSON provisioning.alerting.sloRules;
    grafana-dashboard-providers = {
      mountPath = "/etc/grafana/provisioning/dashboards";
      data."providers.yaml" = builtins.toJSON dashboardProviders;
    };
    grafana-rds-ca = {
      mountPath = "/etc/grafana/rds";
      # RDS's CA bundle for the region, so the database connection verifies
      # the server's name and certificate. Committed rather than fetched:
      # AWS republishes the file when it adds CAs, which would break every
      # render. From
      # https://truststore.pki.rds.amazonaws.com/us-east-2/us-east-2-bundle.pem
      data."ca.pem" =
        assert lib.assertMsg (
          cluster.region == "us-east-2"
        ) "rds-ca-us-east-2.pem is us-east-2's RDS CA bundle; add ${cluster.region}'s";
        builtins.readFile ./rds-ca-us-east-2.pem;
    };
  }
  // builtins.listToAttrs (
    map (
      provider:
      lib.nameValuePair (dashboardConfigMap provider.name) {
        mountPath = dashboardDir provider.name;
        data = builtins.listToAttrs (
          map (file: lib.nameValuePair file.name (builtins.toJSON file.dashboard)) provider.files
        );
      }
    ) provisioning.dashboards
  );

  projectedConfigMaps = lib.filterAttrs (_: map: map ? alsoFrom) configMaps;

  # Secrets: name -> mount path (null: environment only).
  secrets = {
    # Required: Grafana doesn't start without them.
    grafana = "/etc/grafana/secrets";
    # The RDS-managed database secret: `username`, `password`. RDS rotates
    # the password (yearly, ../aws/); Reloader then rolls Grafana.
    grafana-db = "/etc/grafana/database";
    # Optional, each its own ExternalSecret so a missing key leaves the rest.
    grafana-goalert = null;
    grafana-watchdog = null;
  };
  secretFile = secret: key: "$__file{${secrets.${secret}}/${key}}";

  databaseReady = cfg.database.host != null && cfg.database.secret != null;

  # With `localTesting` Grafana is reached through `kubectl port-forward` at
  # http://localhost:3000, and Google signs in back to that address. Browsers
  # accept its secure cookies there, since localhost counts as secure.
  server =
    if cfg.localTesting then
      lib.throwIf cfg.notify
        "macro.grafana: localTesting is for before the switch; turn it off with notify on, or notifications link to localhost."
        {
          domain = "localhost";
          root_url = "http://localhost:3000/";
        }
    else
      {
        domain = cfg.hostname;
        root_url = "https://${cfg.hostname}/";
      };

  # The host's settings (nixos/grafana.nix), with the cluster's paths,
  # hostname, database and HA alerting.
  ini = lib.recursiveUpdate (import "${host}/grafana.nix") {
    server = server // {
      http_addr = "0.0.0.0";
      # A "Request Completed" line for every request, not only failures: its
      # time_ms and referer (the page that asked) are how the Grafana
      # performance dashboard breaks panel-query latency down by dashboard.
      # The node Alloy strips the user's email and the referer's query string
      # from these lines (platform/alloy-node.alloy).
      router_logging = true;
    };
    security.secret_key = secretFile "grafana" "grafana_secret_key";
    # The on-call page (grafana-provisioning/slo/dashboards.nix) for everyone
    # who hasn't picked a home of their own.
    dashboards.default_home_dashboard_path = "${dashboardDir "macro-home"}/home.json";
    "auth.google" = {
      client_id = secretFile "grafana" "google_client_id";
      client_secret = secretFile "grafana" "google_client_secret";
    };
    # The host installs these from Nix; here Grafana fetches the same
    # versions before it starts, and never updates them.
    plugins = {
      preinstall_disabled = false;
      preinstall_auto_update = false;
      preinstall_sync = lib.concatStringsSep "," (
        lib.mapAttrsToList (id: version: "${id}@${version}") cfg.plugins
      );
    };
    database = {
      type = "postgres";
      host = "${toString cfg.database.host}:5432";
      name = "grafana";
      user = secretFile "grafana-db" "username";
      password = secretFile "grafana-db" "password";
      ssl_mode = "verify-full";
      ca_cert_path = "${configMaps.grafana-rds-ca.mountPath}/ca.pem";
    };
    unified_alerting = {
      enabled = true;
      ha_peers = "grafana-headless.${namespace}.svc.cluster.local:9094";
      ha_listen_address = "$__env{POD_IP}:9094";
      ha_advertise_address = "$__env{POD_IP}:9094";
      # A replaced pod's address never comes back.
      ha_reconnect_timeout = "2m";
    };
    # Rule state history: Grafana's database (annotations) for its own views,
    # and Loki, where queries can compare rules' firing with Datadog's
    # (grafana-provisioning/datadog/). Writes go through the query gateway's
    # one push path, reads through its Loki query endpoints.
    "unified_alerting.state_history" = {
      enabled = true;
      backend = "multiple";
      primary = "annotations";
      secondaries = "loki";
      loki_remote_read_url = config.macro.edge.datasourceUrls.loki;
      loki_remote_write_url = config.macro.edge.stateHistoryUrl;
      # The gateway's push path checks it (edge.nix); Grafana sends it on
      # reads too, which the query endpoints ignore.
      loki_basic_auth_username = "state-history";
      loki_basic_auth_password = secretFile "grafana" "otlp_token";
    };
  };

  optionalSecretEnv = secret: key: {
    secretKeyRef = {
      name = secret;
      inherit key;
      optional = true;
    };
  };
in
{
  options.macro.grafana = with lib; {
    hostname = mkOption {
      type = types.str;
      description = "Grafana's public hostname (domain, root URL and the OAuth redirect URI).";
    };
    goalertUrl = mkOption {
      type = types.str;
      description = "GoAlert's base URL, without a trailing slash, for the contact points and the watchdog heartbeat.";
    };
    localTesting = mkOption {
      type = types.bool;
      default = false;
      description = ''
        Serve Grafana at http://localhost:3000 for testing through
        `kubectl port-forward` before the ALB sends `hostname` here. Google
        sign-in then needs http://localhost:3000/login/google as a redirect
        URI of the OAuth client. Off at the switch; can't be on with `notify`.
      '';
    };
    notify = mkOption {
      type = types.bool;
      default = false;
      description = ''
        Whether contact points send. False mutes every route except the
        watchdog heartbeat: only one Grafana may notify, and until the switch
        that is the host's.
      '';
    };
    ruleGroups = mkOption {
      type = types.listOf types.attrs;
      default = [ ];
      description = ''
        Alert rule groups (Grafana provisioning format) of what else runs on
        the cluster, such as Forgejo's (forgejo.nix). Like the cluster's own,
        they go to GoAlert notify: severity critical, `pages = "false"`.
      '';
    };
    deleteRuleUids = mkOption {
      type = types.listOf types.str;
      default = [ ];
      description = ''
        UIDs of provisioned rules to delete from Grafana's database: a rule
        dropped from `ruleGroups` keeps firing until it is listed here.
      '';
    };
    alertTopicArn = mkOption {
      type = types.str;
      description = "SNS topic of the `Macro team email` contact point.";
    };
    plugins = mkOption {
      type = types.attrsOf types.str;
      description = "App plugins and their versions; the host's from nixpkgs.";
    };
    database = {
      host = mkOption {
        type = types.nullOr types.str;
        description = "RDS address (`../aws/` output `grafana_db_address`). Null until the AWS layer is applied: Grafana is scaled to 0.";
      };
      secret = mkOption {
        type = types.nullOr types.str;
        description = "ARN of the RDS-managed password secret (`../aws/` output `grafana_db_secret_arn`).";
      };
      cidrs = mkOption {
        type = types.listOf types.str;
        description = "The private subnets the database can be in, for the egress policy.";
      };
    };
  };

  config.applications.grafana = {
    inherit namespace;

    helm.releases.grafana = {
      chart = charts.grafana-community.grafana;
      values = {
        # The host's version, so both show the same thing side by side.
        image = {
          tag = "13.0.9-distroless";
          sha = "1872f0afe4085c9648715dc95dd334fe0e7b2dd6902d6a94a5d215c5ec48a2af";
        };

        replicas = if databaseReady then 2 else 0;
        deploymentStrategy = workload.surgeOne;
        podDisruptionBudget.maxUnavailable = 1;
        topologySpreadConstraints = workload.spread selector;
        # Peers for HA alerting.
        headlessService = true;

        serviceAccount = {
          create = true;
          name = "grafana";
        };
        # Nothing here reads the Kubernetes API.
        rbac.create = false;
        automountServiceAccountToken = false;
        enableServiceLinks = false;
        securityContext = workload.podSecurity 472;
        # The chart's `helm test` pod; Argo CD would run it as a plain Pod.
        testFramework.enabled = false;
        podLabels."observability.macro.com/aws-apis" = "true";

        # No admin user: everyone signs in with Google (nixos/grafana.nix).
        # This also keeps the chart from generating a random admin password.
        env = {
          GF_SECURITY_DISABLE_INITIAL_ADMIN_CREATION = "true";
          GRAFANA_ALERT_TOPIC_ARN = cfg.alertTopicArn;
          AWS_REGION = cluster.region;
        };
        envValueFrom = {
          GOALERT_GRAFANA_KEY = optionalSecretEnv "grafana-goalert" "goalert_grafana_integration_key";
          GOALERT_GRAFANA_NOTIFY_KEY = optionalSecretEnv "grafana-goalert" "goalert_grafana_notify_integration_key";
          GOALERT_CLUSTER_HEARTBEAT_ID = optionalSecretEnv "grafana-watchdog" "goalert_cluster_heartbeat_id";
        };

        "grafana.ini" = ini;

        extraSecretMounts = lib.mapAttrsToList (name: mountPath: {
          inherit name mountPath;
          secretName = name;
          readOnly = true;
        }) (lib.filterAttrs (_: mountPath: mountPath != null) secrets);
        extraConfigmapMounts = lib.mapAttrsToList (name: map: {
          inherit name;
          inherit (map) mountPath;
          configMap = name;
          readOnly = true;
        }) (lib.filterAttrs (_: map: map ? mountPath && !(map ? alsoFrom)) configMaps);
        extraContainerVolumes = lib.mapAttrsToList (name: configMap: {
          inherit name;
          projected.sources = map (from: { configMap.name = from; }) ([ name ] ++ configMap.alsoFrom);
        }) projectedConfigMaps;
        extraVolumeMounts = lib.mapAttrsToList (name: map: {
          inherit name;
          inherit (map) mountPath;
          readOnly = true;
        }) projectedConfigMaps;

        # Restart on changes the chart's own checksums don't cover:
        # provisioning (read at startup) and rotated secrets (Reloader).
        podAnnotations."checksum/provisioning" = workload.checksum (
          builtins.toJSON (builtins.mapAttrs (_: map: map.data) configMaps)
        );

        # enforce_domain redirects any other Host; probes come by pod IP.
        readinessProbe = {
          httpGet = {
            path = "/api/health";
            port = "grafana";
            httpHeaders = [
              {
                name = "Host";
                value = server.domain;
              }
            ];
          };
          periodSeconds = 5;
          failureThreshold = 3;
        };
        livenessProbe.httpGet.httpHeaders = [
          {
            name = "Host";
            value = server.domain;
          }
        ];
        # Stay in the Service until every proxy has dropped this pod.
        lifecycleHooks.preStop.sleep.seconds = 10;

        resources = {
          requests = {
            cpu = "100m";
            memory = "256Mi";
          };
          limits.memory = "1Gi";
        };
      };
    };

    resources = {
      configMaps = builtins.mapAttrs (_: map: { inherit (map) data; }) configMaps;

      # Only on the Deployment (the chart's `annotations` go on everything).
      deployments.grafana.metadata.annotations."secret.reloader.stakater.com/reload" =
        lib.concatStringsSep "," (builtins.attrNames secrets);

      networkPolicies.grafana.spec = {
        podSelector.matchLabels = selector;
        policyTypes = [
          "Ingress"
          "Egress"
        ];
        ingress = [
          {
            from = [ (workload.pods { "app.kubernetes.io/name" = "edge"; }) ];
            ports = workload.tcpPorts [ 3000 ];
          }
          # The node Alloy scrapes /metrics (backends/default.nix).
          {
            from = [ { namespaceSelector.matchLabels."kubernetes.io/metadata.name" = "alloy"; } ];
            ports = workload.tcpPorts [ 3000 ];
          }
          {
            from = [ (workload.pods selector) ];
            ports = [
              {
                protocol = "TCP";
                port = 9094;
              }
              {
                protocol = "UDP";
                port = 9094;
              }
            ];
          }
        ];
        # HTTPS (Google, grafana.com plugins, GoAlert, AWS) comes from the
        # namespace's `aws-apis` policy.
        egress = [
          {
            to = [ (workload.pods { "app.kubernetes.io/name" = "query-gateway"; }) ];
            ports = workload.tcpPorts [ config.macro.edge.gatewayPort ];
          }
          {
            to = [ (workload.pods selector) ];
            ports = [
              {
                protocol = "TCP";
                port = 9094;
              }
              {
                protocol = "UDP";
                port = 9094;
              }
            ];
          }
          {
            to = workload.cidrs cfg.database.cidrs;
            ports = workload.tcpPorts [ 5432 ];
          }
        ];
      };
    };

    yamls = [
      (workload.externalSecret cluster {
        name = "grafana";
        properties = [
          "google_client_id"
          "google_client_secret"
          "grafana_secret_key"
          # State history's basic auth on the query gateway.
          "otlp_token"
        ];
      })
      (workload.externalSecret cluster {
        name = "grafana-goalert";
        properties = [
          "goalert_grafana_integration_key"
          "goalert_grafana_notify_integration_key"
        ];
      })
      (workload.externalSecret cluster {
        name = "grafana-watchdog";
        properties = [ "goalert_cluster_heartbeat_id" ];
      })
    ]
    ++ lib.optional databaseReady (
      workload.externalSecret cluster {
        name = "grafana-db";
        extract = cfg.database.secret;
        # A rotation invalidates the old password at once: new database
        # connections fail until this refresh and the rollout it triggers.
        refreshInterval = "1m";
      }
    );
  };
}
