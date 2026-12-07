# The cluster autoscaler grows the `ci` node group from zero when runner pods
# are Pending and removes a node after 15 idle minutes. It discovers only the
# Auto Scaling group tagged `macro.com/cluster-autoscaler=ci` (../aws), so it
# never touches the observability node group; that group's tags tell it the
# label and taint a new node gets, which it needs to scale up from zero. Its
# role, from Pod Identity on `kube-system/cluster-autoscaler`, can change only
# that group. It runs on the observability nodes: nothing but runner pods
# tolerates the CI taint.
{
  charts,
  lib,
  config,
  ...
}:
let
  cfg = config.macro.forgejoRunners;
  cluster = config.macro.cluster;
in
{
  applications.cluster-autoscaler = {
    namespace = "kube-system";
    # Synced by hand even while the cluster auto-syncs, like `forgejo`
    # (README "Forgejo runners"): a merge here changes nothing until someone
    # syncs it.
    syncPolicy.autoSync.enable = lib.mkForce false;

    helm.releases.cluster-autoscaler = {
      chart = charts.autoscaler.cluster-autoscaler;
      values = {
        fullnameOverride = "cluster-autoscaler";
        cloudProvider = "aws";
        # Pods can't read instance metadata (hop limit 1), so the region is
        # given.
        awsRegion = cluster.region;
        autoDiscovery = {
          clusterName = cluster.name;
          tags = [ "${cfg.autoscalerTag.key}=${cfg.autoscalerTag.value}" ];
        };
        rbac.serviceAccount.name = "cluster-autoscaler";
        extraArgs = {
          expander = "least-waste";
          scale-down-unneeded-time = "15m";
          # Runner pods keep Docker's data in an emptyDir, which would
          # otherwise keep an idle node from ever being removed.
          skip-nodes-with-local-storage = false;
        };
        resources = {
          requests = {
            cpu = "50m";
            memory = "128Mi";
          };
          limits.memory = "512Mi";
        };
        securityContext = {
          runAsNonRoot = true;
          runAsUser = 65534;
          runAsGroup = 65534;
          seccompProfile.type = "RuntimeDefault";
        };
        containerSecurityContext = {
          allowPrivilegeEscalation = false;
          readOnlyRootFilesystem = true;
          capabilities.drop = [ "ALL" ];
        };
        # Its metrics Service isn't scraped.
        service.create = false;
        nodeSelector."kubernetes.io/os" = "linux";
      };
    };
  };
}
