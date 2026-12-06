# Loki: the official chart in single-binary (monolithic) mode, three replicas,
# one per zone, every stream written to all three (replication 3, quorum 2).
# Chunks and the index live in S3; each pod keeps its WAL on a gp3 volume, so a
# restart replays what it hadn't flushed. Retention, limits, pattern ingestion
# and level detection are the host's (lib.nix `host`).
{
  charts,
  config,
  lib,
  ...
}:
let
  shared = import ./lib.nix;
  inherit (shared) host;
  bucket = config.macro.backends.buckets.loki;

  selector = {
    "app.kubernetes.io/name" = "loki";
    "app.kubernetes.io/instance" = "loki";
  };
in
{
  applications.loki = {
    inherit (shared) namespace;

    helm.releases.loki = {
      chart = charts.grafana-community.loki;
      values = {
        deploymentMode = "Monolithic";

        loki = {
          auth_enabled = false;
          commonConfig.replication_factor = 3;
          schemaConfig = host.loki.schema_config;
          storage = {
            type = "s3";
            bucketNames = {
              chunks = bucket;
              ruler = bucket;
              admin = bucket;
            };
            s3.region = config.macro.cluster.region;
          };
          inherit (host.loki) pattern_ingester;
          # Subqueries each replica runs at once, half the host's 4. Every
          # replica is also an ingester: with 4 each, a line filter over hours
          # of prod ran all three out of memory within six minutes.
          querier = host.loki.querier // {
            max_concurrent = 2;
          };
          limits_config = host.loki.limits_config // {
            # The chart sets 15m; the host runs with Loki's 1h. With a
            # parallelism of 4, 15m splits make long queries slower.
            split_queries_by_interval = null;
            # Subqueries of one query in flight. On a TSDB index this applies,
            # not max_query_parallelism, and its default of 128 let one search
            # take every querier; now one search leaves 2 of the 6 free.
            tsdb_max_query_parallelism = 4;
          };
          # The host's, without its directory: the chart puts everything under
          # /var/loki, the volume.
          compactor = removeAttrs host.loki.compactor [ "working_directory" ];
          analytics = host.loki.analytics;
          # Each stream goes to all three replicas and to a pattern ingester,
          # mostly in other zones; Loki sends both uncompressed by default.
          structuredConfig = {
            ingester_client.grpc_client_config.grpc_compression = "snappy";
            pattern_ingester.client_config.grpc_client_config.grpc_compression = "snappy";
            # Chunks a subquery takes from S3 per batch, plus any overlapping
            # them. It holds two batches (one prefetched), each chunk decoded
            # with its structured-metadata symbols, about 3.5 MB for prod:
            # Loki's 50 held about 0.5 GB for an hour of prod.
            storage_config.max_chunk_batch_size = 10;
          };
        };

        singleBinary = {
          replicas = 3;
          podLabels = shared.awsApis;
          persistence = {
            size = "10Gi";
            storageClass = "gp3";
          };
          podDisruptionBudget.maxUnavailable = 1;
          topologySpreadConstraints = shared.zoneSpread (
            selector // { "app.kubernetes.io/component" = "single-binary"; }
          );
          # The chart sets GOMEMLIMIT to 85% of the limit. Idle, a replica
          # holds about 250 MB live; the rest is for its two subqueries and
          # the ingester side of every querier's.
          resources = {
            requests = {
              cpu = "100m";
              memory = "2Gi";
            };
            limits.memory = "4Gi";
          };
          # The chart publishes starting and stopping pods by default, which
          # would send pushes and queries to a replica replaying its WAL or
          # already shut down. Memberlist has its own Service.
          service.publishNotReadyAddresses = false;
          # Nothing in the single binary talks to the Kubernetes API.
          automountServiceAccountToken = false;
        };
        serviceAccount.automountServiceAccountToken = false;

        # Only the single binary: no simple-scalable targets, no nginx gateway
        # (Grafana's query gateway and Alloy ingest are their own apps), no
        # memcached (the host runs none), no canary, test pod or rules sidecar.
        read.replicas = 0;
        write.replicas = 0;
        backend.replicas = 0;
        gateway.enabled = false;
        chunksCache.enabled = false;
        resultsCache.enabled = false;
        lokiCanary.enabled = false;
        test.enabled = false;
        sidecar.rules.enabled = false;
        memcached.enabled = false;
        # A Role, empty without the rules sidecar, instead of a ClusterRole.
        rbac.namespaced = true;
      };
    };

    # Pushes and queries go to the replica in the client's zone.
    resources.services.loki.spec = shared.sameZone;

    resources.networkPolicies.loki.spec = shared.policy {
      inherit selector;
      ingress = [
        {
          from = [
            shared.writers
            shared.readers
            shared.nodeAlloy
          ];
          ports = shared.tcp [ 3100 ];
        }
      ];
    };
  };
}
