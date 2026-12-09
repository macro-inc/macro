# Alloy ingest: the OTLP receiver behind the edge. It runs the host's own
# infra/stacks/observability/nixos/ingest.alloy with the cluster's addresses
# swapped in: it checks the bearer token (the secret's `otlp_token`), then
# sends logs to Loki, traces to the sampler (./sampler) and metrics to Mimir.
# Three replicas, one per zone; the edge reaches them through their Service.
#
# The cluster adds CloudWatch Logs from Amazon Data Firehose on
# `macro.ingest.firehosePort` (./ingest-firehose.alloy), which join the OTLP
# logs at the memory limiter.
#
# Delta counts and histograms go to Mimir's OTLP endpoint
# (./ingest-delta.alloy): the remote write path drops them.
#
# It also forwards the spans and log records that metrics are derived from to the
# `derived-metrics` application (`macro.derivedMetrics.ingestTap`).
{
  charts,
  config,
  lib,
  ...
}:
let
  cluster = config.macro.cluster;
  namespace = "observability";
  workload = import ./lib/workload.nix { inherit lib; };
  endpoints = import ./backends/endpoints.nix;
  name = "alloy-ingest";
  selector = {
    "app.kubernetes.io/name" = "alloy";
    "app.kubernetes.io/instance" = name;
  };
  credentials = "/etc/alloy/credentials";

  # The host's addresses, each of which must be present, and the cluster's.
  replacements = [
    # Behind the edge instead of the host's nginx.
    {
      from = ''endpoint = "127.0.0.1:4318"'';
      to = ''endpoint = "0.0.0.0:4318"'';
    }
    {
      from = ''"http://127.0.0.1:3100/otlp"'';
      to = ''"${endpoints.loki.otlp}"'';
    }
    # The sampler's headless Service.
    {
      from = ''hostname = "127.0.0.1"'';
      to = ''hostname = "alloy-sampler.${namespace}.svc.cluster.local"'';
    }
    {
      from = ''"http://127.0.0.1:9090/api/v1/write"'';
      to = ''"${endpoints.mimir.push}"'';
    }
    # The cluster's own: room for the copy of a log batch the derived-metrics tap
    # makes, so a burst that fit before it still fits.
    {
      from = ''limit = "768MiB"'';
      to = ''limit = "1536MiB"'';
    }
    # The cluster's own: every span and log record also goes to the
    # derived-metrics tap.
    {
      from = "logs = [otelcol.exporter.otlphttp.loki.input]";
      to = "logs = [otelcol.exporter.otlphttp.loki.input, otelcol.processor.filter.derived.input]";
    }
    # The cluster's own: delta metrics go to Mimir's OTLP endpoint
    # (./ingest-delta.alloy), since the Prometheus conversion drops them.
    {
      from = "metrics = [otelcol.exporter.prometheus.metrics.input]";
      to = "metrics = [otelcol.processor.filter.cumulative.input, otelcol.processor.filter.delta.input]";
    }
    {
      from = "traces = [otelcol.exporter.loadbalancing.sampler.input]";
      to = "traces = [otelcol.exporter.loadbalancing.sampler.input, otelcol.processor.filter.derived.input]";
    }
  ];
  hostConfig = builtins.readFile ../../../../stacks/observability/nixos/ingest.alloy;
  ingestConfig =
    let
      froms = map (r: r.from) replacements;
      missing = lib.filter (from: !lib.hasInfix from hostConfig) froms;
      result = builtins.replaceStrings froms (map (r: r.to) replacements) hostConfig;
    in
    assert lib.assertMsg (
      missing == [ ]
    ) "ingest.alloy no longer contains ${lib.concatStringsSep ", " missing}; update modules/ingest.nix";
    assert lib.assertMsg (
      !lib.hasInfix "127.0.0.1" result
    ) "ingest.alloy has a loopback address modules/ingest.nix doesn't replace";
    result + "\n" + firehoseConfig + "\n" + deltaConfig + "\n" + config.macro.derivedMetrics.ingestTap;
  deltaConfig = builtins.replaceStrings [ "@MIMIR_OTLP@" ] [ endpoints.mimir.otlp ] (
    builtins.readFile ./ingest-delta.alloy
  );
  firehosePort = config.macro.ingest.firehosePort;
  firehoseConfig = builtins.replaceStrings [ "@FIREHOSE_PORT@" ] [ (toString firehosePort) ] (
    builtins.readFile ./ingest-firehose.alloy
  );
in
{
  options.macro.ingest.firehosePort = lib.mkOption {
    type = lib.types.port;
    readOnly = true;
    default = 4319;
    description = "Alloy ingest's port for Amazon Data Firehose deliveries; the edge's /awsfirehose/api/v1/push proxies to it.";
  };

  config.applications.alloy-ingest = {
    inherit namespace;

    helm.releases.${name} = {
      chart = charts.grafana.alloy;
      values = {
        crds.create = false;
        # The image starts as root; 473 is its `alloy` user.
        global.podSecurityContext = workload.podSecurity 473;
        # It reads nothing from the Kubernetes API.
        rbac.create = false;
        serviceAccount.automountServiceAccountToken = false;

        controller = {
          type = "deployment";
          # One in each zone, so each edge zone has its own (the Service
          # below) and the third is a spare. With two, the edge zone without
          # one sent to both, and one replica took three quarters of the
          # spans: 44k of the 58k a second accepted in a load test at prod's
          # busiest minute.
          replicas = 3;
          updateStrategy = workload.surgeOne;
          # Spread each revision on its own, so a rollout ends one per zone:
          # counting the old pods, the last surge pod can land in a zone the
          # last old pod then leaves empty.
          topologySpreadConstraints = map (c: c // { matchLabelKeys = [ "pod-template-hash" ]; }) (
            workload.spread selector
          );
          podDisruptionBudget = {
            enabled = true;
            maxUnavailable = 1;
          };
          podLabels = endpoints.clientLabels.write;
          terminationGracePeriodSeconds = 60;
          volumes.extra = [
            {
              name = "credentials";
              secret.secretName = name;
            }
            {
              name = "data";
              emptyDir = { };
            }
          ];
        };

        alloy = {
          configMap.content = ingestConfig;
          storagePath = "/var/lib/alloy";
          enableReporting = false;
          # ingest.alloy reads the token from $CREDENTIALS_DIRECTORY/otlp_token,
          # as under systemd on the host.
          extraEnv = [
            {
              name = "CREDENTIALS_DIRECTORY";
              value = credentials;
            }
          ];
          extraPorts = [
            {
              name = "otlp-http";
              port = 4318;
              targetPort = 4318;
              protocol = "TCP";
            }
            {
              name = "firehose";
              port = firehosePort;
              targetPort = firehosePort;
              protocol = "TCP";
            }
          ];
          mounts.extra = [
            {
              name = "credentials";
              mountPath = credentials;
              readOnly = true;
            }
            {
              name = "data";
              mountPath = "/var/lib/alloy";
            }
          ];
          securityContext = workload.containerSecurity;
          # Stay in the Service while kube-proxy everywhere drops this pod;
          # then Alloy flushes its queues on SIGTERM.
          lifecycle.preStop.sleep.seconds = 10;
          # 1 GiB above the memory limiter's limit.
          resources = {
            requests = {
              cpu = "100m";
              memory = "512Mi";
            };
            limits.memory = "2560Mi";
          };
        };

        configReloader.securityContext = workload.containerSecurity;
      };
    };

    yamls = [
      (workload.externalSecret cluster {
        inherit name;
        properties = [ "otlp_token" ];
      })
    ];

    # The edge sends to the replica in its own zone.
    resources.services.${name}.spec.trafficDistribution = "PreferSameZone";

    resources.networkPolicies.${name}.spec = {
      podSelector.matchLabels = selector;
      policyTypes = [
        "Ingress"
        "Egress"
      ];
      ingress = [
        {
          from = [ (workload.pods { "app.kubernetes.io/name" = "edge"; }) ];
          ports = workload.tcpPorts [
            4318
            firehosePort
          ];
        }
        workload.scrapedByNodeAlloy
      ];
      # Loki OTLP, Mimir remote write, the sampler's OTLP gRPC.
      egress = [
        {
          to = [ workload.anyPod ];
          ports = workload.tcpPorts [
            3100
            8080
            4317
          ];
        }
      ];
    };
  };
}
