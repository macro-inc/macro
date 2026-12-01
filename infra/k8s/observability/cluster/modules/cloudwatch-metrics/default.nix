# CloudWatch metrics copied into Mimir, so dashboards read them there instead
# of asking CloudWatch on every view: today the prod load balancer counts of
# the SLO and on-call dashboards (alloy.nix). One Alloy replica: two would
# write every bucket twice. Its role (Pod Identity, service account
# `cloudwatch-metrics`) may read CloudWatch metrics and resource tags in
# us-east-1 (../aws modules/pod-identity.nix).
#
# History it can't write (before it started, gaps after restarts) comes from
# `nix run .#backfill-alb` (scripts/backfill-alb.sh), through Mimir's
# out-of-order window.
{
  charts,
  lib,
  ...
}:
let
  namespace = "observability";
  workload = import ../lib/workload.nix { inherit lib; };
  endpoints = import ../backends/endpoints.nix;
  name = "cloudwatch-metrics";
  selector = {
    "app.kubernetes.io/name" = "alloy";
    "app.kubernetes.io/instance" = name;
  };
in
{
  config.applications.${name} = {
    inherit namespace;

    helm.releases.${name} = {
      chart = charts.grafana.alloy;
      values = {
        fullnameOverride = name;
        crds.create = false;
        # The image starts as root; 473 is its `alloy` user.
        global.podSecurityContext = workload.podSecurity 473;
        # It reads nothing from the Kubernetes API. Pod Identity mounts its
        # own token, so the service account's isn't needed.
        rbac.create = false;
        serviceAccount = {
          create = true;
          name = name;
          automountServiceAccountToken = false;
        };

        controller = {
          type = "deployment";
          replicas = 1;
          # Replace, never run two: both would write the same buckets.
          updateStrategy.type = "Recreate";
          podLabels = endpoints.clientLabels.write // {
            "observability.macro.com/aws-apis" = "true";
          };
          volumes.extra = [
            {
              name = "data";
              emptyDir = { };
            }
          ];
        };

        alloy = {
          configMap.content = import ./alloy.nix {
            inherit lib;
            mimirPush = endpoints.mimir.push;
          };
          storagePath = "/var/lib/alloy";
          enableReporting = false;
          mounts.extra = [
            {
              name = "data";
              mountPath = "/var/lib/alloy";
            }
          ];
          securityContext = workload.containerSecurity;
          resources = {
            requests = {
              cpu = "10m";
              memory = "96Mi";
            };
            limits.memory = "256Mi";
          };
        };

        configReloader.securityContext = workload.containerSecurity;
      };
    };

    resources.networkPolicies.${name}.spec = {
      podSelector.matchLabels = selector;
      policyTypes = [
        "Ingress"
        "Egress"
      ];
      ingress = [ workload.scrapedByNodeAlloy ];
      # Mimir's remote write; CloudWatch, the tagging API and STS go through
      # `allow-aws-apis` (platform/observability-namespace.nix).
      egress = [
        {
          to = [ workload.anyPod ];
          ports = workload.tcpPorts [ 8080 ];
        }
      ];
    };
  };
}
