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
    maxJobs = mkOption {
      type = types.ints.positive;
      default = 8;
      description = ''
        Most runner Jobs at once: two fit on each `ci` node (README "Forgejo
        runners"), and the group has at most four (../aws).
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
