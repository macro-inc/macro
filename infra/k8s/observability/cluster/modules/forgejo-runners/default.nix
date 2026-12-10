# Forgejo Actions runners that scale to zero: KEDA starts one runner Job per
# job waiting in Forgejo, the cluster autoscaler adds a `ci` node for it, and
# the node goes again after 15 idle minutes. Three applications:
#
# - `keda` (keda.nix): the operator that watches Forgejo's queue;
# - `cluster-autoscaler` (cluster-autoscaler.nix): grows and shrinks the `ci`
#   node group (../aws);
# - `forgejo-runners` (runners.nix): the ScaledJob, the shared cache server
#   and their policies.
#
# Synced before ../aws or Forgejo exist, none of them does harm: the scaler
# errors and starts nothing, the autoscaler finds no group, the
# ExternalSecrets wait for their secrets.
{ lib, ... }:
{
  imports = [
    ./keda.nix
    ./cluster-autoscaler.nix
    ./runners.nix
  ];

  options.macro.forgejoRunners = with lib; {
    namespace = mkOption {
      type = types.str;
      default = "forgejo-runners";
      description = "Namespace of the runner Jobs and the cache server.";
    };
    org = mkOption {
      type = types.str;
      default = "macro";
      description = "Forgejo organization the runners are registered to and whose waiting jobs start them.";
    };
    forgejo = {
      url = mkOption {
        type = types.str;
        default = "http://forgejo-http.forgejo.svc.cluster.local:3000";
        description = "Forgejo's in-cluster HTTP Service (modules/forgejo.nix), for the runners and KEDA.";
      };
      port = mkOption {
        type = types.port;
        default = 3000;
        description = "Forgejo's HTTP container port, which NetworkPolicies name.";
      };
      peer = mkOption {
        type = types.attrs;
        default = {
          namespaceSelector.matchLabels."kubernetes.io/metadata.name" = "forgejo";
          podSelector.matchLabels."app.kubernetes.io/name" = "forgejo";
        };
        description = "NetworkPolicy peer that selects the Forgejo server's pods.";
      };
    };
    keda = {
      namespace = mkOption {
        type = types.str;
        default = "keda";
        description = "Namespace of the KEDA operator.";
      };
      metricsPort = mkOption {
        type = types.port;
        default = 8080;
        description = "The KEDA operator's Prometheus metrics port (`/metrics`).";
      };
    };
    autoscalerTag = {
      key = mkOption {
        type = types.str;
        default = "macro.com/cluster-autoscaler";
        description = "Tag on the `ci` Auto Scaling group by which the autoscaler finds it (../aws).";
      };
      value = mkOption {
        type = types.str;
        default = "ci";
        description = "Value of that tag.";
      };
    };
    kedaToken = mkOption {
      type = types.str;
      default = "forgejo/keda-token";
      description = "Secrets Manager secret (plain text): the Forgejo token KEDA reads waiting jobs with (../aws).";
    };
    # The Namespace (namespace.so) backend, beside the cluster one: its own
    # ScaledJob, labels and runner registration (runners.nix).
    namespaceCloud = {
      enable = mkOption {
        type = types.bool;
        # Off: connect's CI measured slower there (cold cache, README
        # "Namespace"), and it needs a least-privilege workspace token.
        default = false;
        description = "Whether jobs with `namespaceCloud.labels` run on Namespace instances.";
      };
      labels = mkOption {
        type = types.listOf types.str;
        default = [ "namespace-amd64-8x16" ];
        description = ''
          Opt-in `runs-on` labels for Namespace, one per shape: a workflow
          that asks for one runs there; every other job stays on the cluster.
        '';
      };
      maxJobs = mkOption {
        type = types.ints.positive;
        default = 20;
        description = "Most Namespace instances at once (the workspace's vCPU limit is shared with Macro's GitHub CI).";
      };
      tokenSecret = mkOption {
        type = types.str;
        default = "forgejo/nsc-token";
        description = "Secrets Manager secret: the JSON token file `nsc token create --token_file` writes (../aws).";
      };
      machineType = mkOption {
        type = types.str;
        default = "linux/amd64:8x16";
        description = "Shape of each job's Namespace instance.";
      };
      duration = mkOption {
        type = types.str;
        default = "120m";
        description = "Hard cap on an instance's life: the longest job plus `idleMinutes`.";
      };
      capacityWaitMinutes = mkOption {
        type = types.ints.positive;
        default = 60;
        description = "How long a launcher retries while the workspace is at its concurrency limit (shared with Macro's GitHub CI).";
      };
      cacheVolume = mkOption {
        type = types.str;
        default = "cache:forgejo-ci:/cache:100gb";
        description = ''
          Namespace cache volume for the runner's own `actions/cache` server
          (`--volume`): each instance forks the latest committed copy, and
          commits it back when the runner exits 0.
        '';
      };
      nsc = {
        version = mkOption {
          type = types.str;
          default = "0.0.605";
          description = "Namespace's CLI, downloaded by the launcher pod.";
        };
        sha256 = mkOption {
          type = types.str;
          default = "dd54a0f777f92d8da3448f04344e206516ffe6c0a187e71a23b22c05516e0595";
          description = "SHA-256 of `nsc_<version>_linux_arm64.tar.gz` (the launcher runs on arm64 nodes).";
        };
      };
      image = mkOption {
        type = types.str;
        default = "docker.io/library/alpine:3.22@sha256:49340b346798875b5592e5d420241f2f9cfba5f47e62ebb1446a1b34734e898f";
        description = "The launcher pod's image (busybox sh, wget, sha256sum, tar).";
      };
    };
    maxJobs = mkOption {
      type = types.ints.positive;
      default = 16;
      description = ''
        Most cluster runner Jobs at once: two fit on each `ci` node (README
        "Forgejo runners"), and the group has at most eight (../aws), so a
        16-job CI run starts at once.
      '';
    };
    privateCidrs = mkOption {
      type = types.listOf types.str;
      description = ''
        Addresses a job may never reach, whatever the internet rule allows:
        the VPC, the cluster's Service range and link-local (instance
        metadata, the Pod Identity agent).
      '';
    };
  };
}
