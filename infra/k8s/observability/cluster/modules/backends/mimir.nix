# Mimir in monolithic mode (`-target=all`), three replicas, one per zone, in
# place of the host's Prometheus. Every series is written to all three
# ingesters (replication 3, quorum 2), so a rollout or a lost node keeps
# writes and queries up, which a single Prometheus can't. Blocks go to S3
# after two hours; each pod keeps its TSDB head, WAL and the store gateway's
# and compactor's working files on a gp3 volume.
#
# Hand-written: the mimir-distributed chart has no monolithic mode.
#
# Same endpoints as Prometheus had, at Mimir's paths (endpoints.nix):
# remote write at /api/v1/push, OTLP at /otlp/v1/metrics, the query API under
# /prometheus. Same 30 days, exemplars on.
#
# The ruler evaluates recording rules only (`macro.backends.mimir.ruleNamespaces`),
# read from a ConfigMap; alert rules are Grafana's, so they reach GoAlert.
{ config, lib, ... }:
let
  shared = import ./lib.nix;
  inherit (shared) namespace;
  inherit (config.macro.cluster) region;

  name = "mimir";
  image = "docker.io/grafana/mimir:3.2.5";
  selector = {
    "app.kubernetes.io/name" = name;
    "app.kubernetes.io/instance" = name;
  };
  ports = {
    http = 8080;
    grpc = 9095;
    gossip = 7946;
  };
  data = "/data";

  # Without multitenancy every series belongs to the tenant `anonymous`, and
  # the ruler's local store is a directory per tenant.
  rules = "/rules";
  tenant = "anonymous";
  ruleNamespaces = config.macro.backends.mimir.ruleNamespaces;
  ruleFiles = lib.mapAttrs' (
    namespace: groups: lib.nameValuePair "${namespace}.yaml" (shared.toYAML { inherit groups; })
  ) ruleNamespaces;
  recordingOnly = lib.all (
    groups: lib.all (group: lib.all (rule: rule ? record && !(rule ? alert)) group.rules) groups
  ) (lib.attrValues ruleNamespaces);

  mimirConfig = shared.toYAML {
    multitenancy_enabled = false;
    usage_stats.enabled = false;

    server = {
      http_listen_port = ports.http;
      grpc_listen_port = ports.grpc;
      log_level = "info";
    };

    memberlist = {
      join_members = [ "dns+${name}-headless.${namespace}.svc.cluster.local:${toString ports.gossip}" ];
      bind_port = ports.gossip;
      # Loki and Tempo gossip on the same port; never merge rings with them.
      cluster_label = "${name}.${namespace}";
    };

    # One bucket, a prefix per component.
    common.storage = {
      backend = "s3";
      s3 = {
        endpoint = "s3.${region}.amazonaws.com";
        inherit region;
        bucket_name = shared.buckets.mimir;
      };
    };
    blocks_storage = {
      storage_prefix = "blocks";
      tsdb.dir = "${data}/tsdb";
      bucket_store.sync_dir = "${data}/tsdb-sync";
    };
    # The ruler is part of `all`; the replicas share its groups out over its
    # ring. Its rules are the ConfigMap's files, read-only: rules sent to its
    # API are refused. It rereads them every minute (Mimir's default is ten),
    # so a change needs no restart.
    ruler_storage = {
      backend = "local";
      local.directory = rules;
    };
    ruler = {
      rule_path = "${data}/ruler";
      poll_interval = "1m";
    };
    compactor.data_dir = "${data}/compactor";
    activity_tracker.filepath = "${data}/metrics-activity.log";

    # Cost attribution: series and samples counted by a label of the series
    # (`limits.cost_attribution_trackers`), so a series limit names the job
    # that reached it (grafana-provisioning/telemetry-limits.nix). Mimir runs
    # it only with a registry path; its trackers are `internal`, so their
    # metrics are on /metrics, which the node Alloy already scrapes, and the
    # path serves nothing.
    cost_attribution_registry_path = "/usage-metrics";

    # Each sample goes to all three ingesters, two of them in other zones, and
    # Mimir sends them uncompressed by default: about 10 times the bytes the
    # senders' snappy remote write took in, most of the cluster's cross-zone
    # traffic.
    ingester_client.grpc_client_config.grpc_compression = "snappy";

    ingester.ring = {
      replication_factor = 3;
      tokens_file_path = "${data}/ingester-tokens";
    };
    store_gateway.sharding_ring = {
      replication_factor = 3;
      tokens_file_path = "${data}/store-gateway-tokens";
    };

    # Mimir queues each query's work, after sharding and time splitting, and
    # past 100 queued parts per pod refuses with 429. A Grafana dashboard loads
    # all its panels at once: one pod refused 38 of the agents dashboard's 43
    # queries. In a local replay, two loads at once fit under 2000.
    query_scheduler.max_outstanding_requests_per_tenant = 2000;

    limits = {
      # Prometheus' --storage.tsdb.retention.time on the host.
      compactor_blocks_retention_period = "30d";
      # Prometheus' --enable-feature=exemplar-storage, at its default size.
      # The sampler's span metrics carry trace IDs as exemplars.
      max_global_exemplars_per_user = 100000;
      # Prometheus has no series limit; Mimir defaults to 150k. Dev and the
      # cluster's own series are about 185k; prod adds up to 20k custom
      # metrics and the samplers' span metrics and service graphs.
      max_global_series_per_user = 450000;
      # So that one metric whose label turns out to be free text can't take
      # them all. The span metrics, by endpoint, peer and status, expect about
      # 15k each at prod; their connector caps series per service and
      # sampler replica, not per metric, so a bad sender can take more.
      max_global_series_per_metric = 50000;
      # OTLP delta counts and histograms are stored as they come instead of
      # refused; queries sum them with sum_over_time. Experimental in Mimir.
      otel_native_delta_ingestion = true;
      # Mimir's 10k samples/s would cut off senders catching up after an
      # outage; the cluster takes about 3k/s. Each distributor enforces its
      # share (a third), and the edge, in two zones, writes to the two
      # distributors there: 75k leaves 50k usable.
      ingestion_rate = 75000;
      ingestion_burst_size = 750000;
      # When a series was first and last written in a range, without a
      # subquery. Experimental in Mimir.
      enabled_promql_experimental_functions = "ts_of_first_over_time,ts_of_last_over_time";
      # Samples up to the retention old are accepted after newer ones:
      # history copied in afterwards (`nix run .#backfill-alb`), and senders
      # catching up after an outage. Mimir holds them in the ingesters until
      # their next block cut, so a backfill shows in queries older than 12 h
      # only after two or three hours.
      out_of_order_time_window = "30d";
      # Active series (cortex_ingester_attributed_active_series), received
      # and refused samples (cortex_distributor_received_attributed_samples_total,
      # cortex_discarded_attributed_samples_total, with `reason`) by the
      # series' `job`, as `attributed_job`: the scrape sets `job` itself.
      # About as many series as jobs, per ingester and distributor; past
      # max_cost_attribution_cardinality (2,000 jobs) all count as
      # __overflow__. Experimental in Mimir.
      cost_attribution_trackers.by-job = {
        labels = [
          {
            input = "job";
            output = "attributed_job";
          }
        ];
        internal = true;
      };
    };
  };

  memoryLimitMiB = 3072;
in
{
  options.macro.backends.mimir.ruleNamespaces = lib.mkOption {
    # A name is a ConfigMap key (at most 253 characters, with `.yaml`) and a
    # file name: no dots, slashes or colons.
    type = lib.types.addCheck (lib.types.attrsOf (lib.types.listOf lib.types.attrs)) (
      namespaces:
      lib.all (name: builtins.match "[a-z][a-z0-9_-]{0,62}" name != null) (lib.attrNames namespaces)
    );
    default = { };
    example = {
      errors = [
        {
          name = "errors.issues";
          interval = "1m";
          rules = [
            {
              record = "job:up:sum";
              expr = "sum by (job) (up)";
            }
          ];
        }
      ];
    };
    description = ''
      Recording rules Mimir's ruler evaluates and writes back to Mimir: one rule
      file (namespace) per attribute, each a list of Prometheus rule groups.
      Recording rules only; alerts are Grafana-managed so they route through
      GoAlert. `nix run .#validate` checks them with promtool.
    '';
  };

  config.applications.mimir = {
    inherit namespace;

    resources = {
      serviceAccounts.${name}.automountServiceAccountToken = false;

      configMaps.${name}.data."mimir.yaml" = mimirConfig;
      # Mounted as a directory, not by subPath, so a change reaches running
      # pods without a restart.
      configMaps."${name}-rules".data =
        assert lib.assertMsg recordingOnly
          "macro.backends.mimir.ruleNamespaces holds recording rules only; alert rules are Grafana's (grafana-provisioning).";
        ruleFiles;

      statefulSets.${name}.spec = {
        replicas = 3;
        serviceName = "${name}-headless";
        # All three start together: no ingester is ready before it has
        # joined a ring that can take writes at replication 3.
        podManagementPolicy = "Parallel";
        selector.matchLabels = selector;
        template = {
          metadata = {
            labels = selector // shared.awsApis;
            annotations."checksum/config" = builtins.hashString "sha256" mimirConfig;
          };
          spec = {
            serviceAccountName = name;
            securityContext = shared.podSecurityContext 10001;
            topologySpreadConstraints = shared.zoneSpread selector;
            affinity.podAntiAffinity.requiredDuringSchedulingIgnoredDuringExecution = [
              {
                labelSelector.matchLabels = selector;
                topologyKey = "kubernetes.io/hostname";
              }
            ];
            # An ingester leaving the ring hands nothing over (the other two
            # hold its series), but give the TSDB head time to close cleanly.
            terminationGracePeriodSeconds = 300;
            containers = [
              {
                inherit name image;
                args = [
                  "-target=all"
                  "-config.file=/etc/mimir/mimir.yaml"
                ];
                env = [
                  {
                    name = "GOMEMLIMIT";
                    value = "${toString (memoryLimitMiB * 85 / 100)}MiB";
                  }
                ];
                ports = [
                  {
                    name = "http-metrics";
                    containerPort = ports.http;
                  }
                  {
                    name = "grpc";
                    containerPort = ports.grpc;
                  }
                  {
                    name = "memberlist";
                    containerPort = ports.gossip;
                  }
                ];
                # No liveness probe: restarting a slow ingester only makes it
                # replay its WAL again.
                readinessProbe = {
                  httpGet = {
                    path = "/ready";
                    port = "http-metrics";
                  };
                  initialDelaySeconds = 15;
                  periodSeconds = 10;
                };
                resources = {
                  requests = {
                    cpu = "100m";
                    memory = "1536Mi";
                  };
                  limits.memory = "${toString memoryLimitMiB}Mi";
                };
                securityContext = shared.containerSecurityContext;
                volumeMounts = [
                  {
                    name = "config";
                    mountPath = "/etc/mimir";
                  }
                  {
                    name = "data";
                    mountPath = data;
                  }
                  {
                    name = "tmp";
                    mountPath = "/tmp";
                  }
                  {
                    name = "rules";
                    mountPath = "${rules}/${tenant}";
                  }
                ];
              }
            ];
            volumes = [
              {
                name = "config";
                configMap.name = name;
              }
              {
                name = "tmp";
                emptyDir = { };
              }
              {
                name = "rules";
                configMap.name = "${name}-rules";
              }
            ];
          };
        };
        volumeClaimTemplates = [
          {
            metadata.name = "data";
            spec = {
              accessModes = [ "ReadWriteOnce" ];
              storageClassName = "gp3";
              resources.requests.storage = "20Gi";
            };
          }
        ];
      };

      services = {
        # Writers and readers go to the replica in their own zone, which
        # replicates to the others (`shared.sameZone`).
        ${name}.spec = shared.sameZone // {
          inherit selector;
          ports = [
            {
              name = "http-metrics";
              port = ports.http;
              targetPort = "http-metrics";
            }
            {
              name = "grpc";
              port = ports.grpc;
              targetPort = "grpc";
            }
          ];
        };
        # Memberlist peers find each other through this, ready or not.
        "${name}-headless".spec = {
          inherit selector;
          clusterIP = "None";
          publishNotReadyAddresses = true;
          ports = [
            {
              name = "memberlist";
              port = ports.gossip;
              targetPort = "memberlist";
            }
            {
              name = "grpc";
              port = ports.grpc;
              targetPort = "grpc";
            }
          ];
        };
      };

      podDisruptionBudgets.${name}.spec = {
        maxUnavailable = 1;
        selector.matchLabels = selector;
      };

      networkPolicies.${name}.spec = shared.policy {
        inherit selector;
        ingress = [
          {
            from = [
              shared.writers
              shared.readers
              shared.nodeAlloy
            ];
            ports = shared.tcp [ ports.http ];
          }
        ];
      };
    };
  };
}
