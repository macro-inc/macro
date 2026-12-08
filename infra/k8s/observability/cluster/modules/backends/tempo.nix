# Tempo: the tempo-distributed chart on the classic ingester write path
# (Tempo 2.x, no Kafka). Three ingesters, one per zone, every span on all
# three (replication 3, quorum 2), each with its WAL on a gp3 volume; blocks
# in S3. Two of each stateless part (three distributors and three queriers,
# one per zone), so a rollout or a lost node keeps ingest and queries up; one
# compactor, which only works in the background. Reads go through a memcached
# (`memcached` below). Distributors already send to the ingesters and
# generators with snappy, Tempo's default.
#
# The compactor and queriers hold whole traces, so a few large ones set their
# memory: at 1Gi both ran out on dev traffic alone, and at 2.5Gi the
# compactor still ran out within seconds of starting to compact, so blocks
# piled up unmerged and past retention. The compactor also merges fewer traces
# per output block than Tempo's default. It runs on the m7g.xlarge nodes'
# headroom; a second compactor would double its reservation.
#
# The compactor waits a minute for its ring and then reads the whole
# blocklist before /ready answers, which outlasted the chart's liveness
# probe (60s delay, three misses), so its probe waits longer.
#
# The metrics generator only keeps recent blocks for TraceQL metrics: span
# metrics and service graphs come from the sampler (../sampler), before it
# drops anything. Retention and processors are the host's (lib.nix `host`).
{
  charts,
  config,
  ...
}:
let
  shared = import ./lib.nix;
  inherit (shared) host;
  inherit (config.macro.cluster) region;

  selector = {
    "app.kubernetes.io/name" = "tempo";
    "app.kubernetes.io/instance" = "tempo";
  };
  component = name: selector // { "app.kubernetes.io/component" = name; };
  # The chart reads these through `tpl`, so it takes YAML text; JSON is YAML.
  spread = name: builtins.toJSON (shared.zoneSpread (component name));

  resources = request: limit: {
    requests = {
      cpu = "50m";
      memory = request;
    };
    limits.memory = limit;
  };

  stateless = name: replicas: request: limit: {
    inherit replicas;
    topologySpreadConstraints = spread name;
    resources = resources request limit;
  };

  # The Go runtime collects harder as it nears this, before the kernel kills
  # the container at `limit`.
  goMemLimit = limit: [
    {
      name = "GOMEMLIMIT";
      value = "${toString (limit * 85 / 100)}MiB";
    }
  ];

  volume = {
    enabled = true;
    size = "10Gi";
    storageClass = "gp3";
  };

  # Tempo's read cache: each block's bloom filters and parquet footer, and the
  # query frontend's results per block for searches and tag lookups, so a
  # repeated or overlapping lookup reads only blocks it hasn't seen. The
  # whole bucket's blooms and footers are a few hundred MB. Carries Tempo's
  # labels, so the `tempo` policy lets Tempo's pods in and nothing else.
  memcached = rec {
    name = "tempo-memcached";
    port = 11211;
    labels = component "memcached";
    # Memcached's own limit; the container gets room for its connections.
    cacheMiB = 1024;
    image = "docker.io/library/memcached:1.6.43-alpine";
  };
in
{
  applications.tempo = {
    inherit (shared) namespace;

    helm.releases.tempo = {
      chart = charts.grafana-community.tempo-distributed;
      values = {
        reportingEnabled = false;
        traces.otlp = {
          grpc = {
            enabled = true;
            # The default is 4 MiB, which a batch of 1024 spans can exceed.
            receiverConfig = {
              max_recv_msg_size_mib = 16;
              # The samplers reconnect every few minutes, and so get the
              # distributor in their own zone again after a rollout or a
              # failover had sent them elsewhere.
              keepalive.server_parameters = {
                max_connection_age = "5m";
                max_connection_age_grace = "1m";
              };
            };
          };
          http.enabled = true;
        };

        tempo = {
          # Every part but the distributor reads or writes the bucket.
          podLabels = shared.awsApis;
          podSecurityContext = shared.podSecurityContext 1000;
          securityContext = shared.containerSecurityContext;
          structuredConfig = {
            # The chart's 4 MiB is less than a distributor may take in (below);
            # it forwards what it took in to each ingester in one message.
            server = {
              grpc_server_max_recv_msg_size = 16777216;
              grpc_server_max_send_msg_size = 16777216;
            };
            inherit (host.tempo) query_frontend;
            ingester.max_block_duration = host.tempo.ingester.max_block_duration;
            compactor.compaction = {
              inherit (host.tempo.compactor.compaction) block_retention;
              # Tempo's default is 6M.
              max_compaction_objects = 1000000;
            };
          };
        };
        serviceAccount.automountServiceAccountToken = false;

        storage.trace = {
          backend = "s3";
          s3 = {
            bucket = config.macro.backends.buckets.tempo;
            inherit region;
            endpoint = "s3.${region}.amazonaws.com";
          };
          # A trace-by-ID lookup reads every block whose bloom filter has the
          # trace on this many workers at once. The chart's 400 let one
          # long-lived trace, a few MB in each of dozens of blocks, take a
          # querier past its memory in seconds. Bloom checks are cached, so a
          # lookup of an ordinary trace barely waits for a worker.
          pool.max_workers = 10;
        };
        overrides.defaults = host.tempo.overrides.defaults;

        # The chart's memcached would run as Tempo's service account, which
        # holds the bucket's Pod Identity; ours (below) runs as its own. With
        # the chart's off, it copies `cache` into the config as is.
        memcached.enabled = false;
        cache.caches = [
          {
            memcached = {
              # Every replica, through the headless Service.
              addresses = "dns+${memcached.name}.${shared.namespace}.svc.cluster.local:${toString memcached.port}";
              consistent_hash = true;
              # Bloom checks wait on the cache inside trace-by-ID's 10 workers,
              # so a stalled cache costs each read about 100ms (dialing and each
              # socket read are timed apart) before S3, and one that refuses
              # connections is skipped: after more than 10 failed dials in a
              # row Tempo goes to S3 alone for 10s.
              timeout = "100ms";
              circuit_breaker_consecutive_failures = 10;
              circuit_breaker_timeout = "10s";
              circuit_breaker_interval = "10s";
              # Below memcached's own item limit (below), so Tempo doesn't send
              # what the server would refuse.
              max_item_size = 4000000;
            };
            roles = [
              "bloom"
              "parquet-footer"
              "frontend-search"
            ];
          }
        ];

        ingester = {
          replicas = 3;
          persistence = volume;
          topologySpreadConstraints = spread "ingester";
          # Never two on one node (the chart only prefers it): their volumes
          # would pin them together, and losing that node would lose quorum.
          affinity = builtins.toJSON {
            podAntiAffinity.requiredDuringSchedulingIgnoredDuringExecution = [
              {
                labelSelector.matchLabels = component "ingester";
                topologyKey = "kubernetes.io/hostname";
              }
            ];
          };
          # 2.2-2.5 GiB at 31k spans a second in; requested near what the
          # busiest minute uses so the scheduler leaves room for it.
          extraEnv = goMemLimit 5120;
          resources = resources "3Gi" "5Gi";
        };
        # One per zone, so each sampler sends to the one in its own zone (the
        # Service below). Its gRPC connection is long-lived: with two, all
        # three samplers had ended up on one.
        distributor = stateless "distributor" 3 "128Mi" "512Mi";
        # Each search job can read a block's largest traces, so a querier runs
        # few at once (the chart's 20 ran out of memory on one wide search).
        # One per zone: a 7-day tag lookup is a couple of thousand jobs, and
        # they wait in the frontend's queue for a querier.
        querier = stateless "querier" 3 "1Gi" "4Gi" // {
          config.max_concurrent_queries = 5;
          extraEnv = goMemLimit 4096;
        };
        queryFrontend = stateless "query-frontend" 2 "128Mi" "512Mi";
        compactor = stateless "compactor" 1 "4Gi" "6Gi" // {
          livenessProbe = {
            httpGet = {
              path = "/ready";
              port = "http-metrics";
            };
            initialDelaySeconds = 180;
            timeoutSeconds = 5;
          };
        };

        metricsGenerator = stateless "metrics-generator" 2 "256Mi" "2Gi" // {
          enabled = true;
          extraEnv = goMemLimit 2048;
          kind = "StatefulSet";
          persistence = volume;
          config = {
            inherit (host.tempo.metrics_generator) metrics_ingestion_time_range_slack processor;
          };
        };
      };
    };

    resources.services.tempo-distributor.spec = shared.sameZone;

    # One replica: losing it loses only cached reads, which Tempo makes again
    # from S3. Its own service account, without the bucket's Pod Identity.
    resources.serviceAccounts.${memcached.name}.automountServiceAccountToken = false;
    resources.deployments.${memcached.name}.spec = {
      replicas = 1;
      selector.matchLabels = memcached.labels;
      template = {
        metadata.labels = memcached.labels;
        spec = {
          serviceAccountName = memcached.name;
          securityContext = shared.podSecurityContext 11211;
          containers = [
            {
              name = "memcached";
              inherit (memcached) image;
              args = [
                "--memory-limit=${toString memcached.cacheMiB}"
                "--conn-limit=1024"
                # A footer of the largest blocks is ~270 KB.
                "--max-item-size=4m"
              ];
              ports = [
                {
                  name = "client";
                  containerPort = memcached.port;
                }
              ];
              readinessProbe.tcpSocket.port = "client";
              resources = {
                requests = {
                  cpu = "50m";
                  memory = "${toString (memcached.cacheMiB + 128)}Mi";
                };
                limits.memory = "${toString (memcached.cacheMiB + 256)}Mi";
              };
              securityContext = shared.containerSecurityContext;
            }
          ];
        };
      };
    };
    # Headless: Tempo resolves every replica and hashes keys across them.
    resources.services.${memcached.name}.spec = {
      clusterIP = "None";
      selector = memcached.labels;
      ports = [
        {
          name = "client";
          inherit (memcached) port;
          targetPort = "client";
        }
      ];
    };

    resources.networkPolicies = {
      tempo.spec = shared.policy {
        inherit selector;
        # Every part's /metrics.
        ingress = [
          {
            from = [ shared.nodeAlloy ];
            ports = shared.tcp [ 3200 ];
          }
        ];
      };
      # OTLP in, only at the distributors.
      tempo-distributor.spec = {
        podSelector.matchLabels = component "distributor";
        policyTypes = [ "Ingress" ];
        ingress = [
          {
            from = [ shared.writers ];
            ports = shared.tcp [
              4317
              4318
            ];
          }
        ];
      };
      # Queries in, only at the query frontends.
      tempo-query-frontend.spec = {
        podSelector.matchLabels = component "query-frontend";
        policyTypes = [ "Ingress" ];
        ingress = [
          {
            from = [ shared.readers ];
            ports = shared.tcp [ 3200 ];
          }
        ];
      };
    };
  };
}
