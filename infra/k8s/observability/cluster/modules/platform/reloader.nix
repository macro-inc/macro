# Reloader rolls a Deployment when a Secret it names changes. Grafana and
# Forgejo need it: RDS rotates their database passwords and both read the
# password only at startup. It acts only on workloads annotated
# `secret.reloader.stakater.com/reload: <secret>,...`, and only in
# `observability` and the namespaces in `macro.reloader.namespaces`, with a
# Role in each (no ClusterRole).
{
  charts,
  config,
  lib,
  ...
}:
let
  namespace = "observability";
in
{
  options.macro.reloader.namespaces = lib.mkOption {
    type = lib.types.listOf lib.types.str;
    default = [ ];
    description = "Namespaces besides `observability` whose annotated workloads Reloader rolls.";
  };

  config.applications.reloader = {
    inherit namespace;

    helm.releases.reloader = {
      chart = charts.stakater.reloader;
      # With `namespaces` the chart makes the same Role and RoleBinding in
      # each one; nixidy keys objects by kind and name, so those outside
      # `observability` get the namespace in their names.
      transformer = map (
        object:
        let
          ns = object.metadata.namespace or namespace;
          suffix = name: "${name}-${ns}";
        in
        if
          ns == namespace
          || !(builtins.elem object.kind [
            "Role"
            "RoleBinding"
          ])
        then
          object
        else
          lib.recursiveUpdate object (
            {
              metadata.name = suffix object.metadata.name;
            }
            // lib.optionalAttrs (object.kind == "RoleBinding") {
              roleRef.name = suffix object.roleRef.name;
            }
          )
      );
      values.reloader = {
        watchGlobally = false;
        # The release namespace is always watched.
        inherit (config.macro.reloader) namespaces;
        # Restarts through a pod template annotation instead of an
        # environment variable, which Argo CD would see as drift and undo.
        reloadStrategy = "annotations";
        # A Secret can appear after its pod started: an ExternalSecret whose
        # key is added to Secrets Manager later creates it then (Grafana's
        # optional ones). Not again for every Secret when Reloader restarts:
        # `syncAfterRestart` stays off.
        reloadOnCreate = true;
        syncAfterRestart = false;
        ignoreConfigMaps = true;
        readOnlyRootFileSystem = true;
        deployment = {
          containerSecurityContext = {
            allowPrivilegeEscalation = false;
            capabilities.drop = [ "ALL" ];
          };
          resources = {
            requests = {
              cpu = "10m";
              memory = "64Mi";
            };
            limits.memory = "256Mi";
          };
        };
      };
    };

    # It only talks to the API server (EKS endpoints on 443; 6443 on kind).
    resources.networkPolicies.reloader.spec = {
      podSelector.matchLabels."app.kubernetes.io/name" = "reloader";
      policyTypes = [
        "Ingress"
        "Egress"
      ];
      egress = [
        {
          ports =
            map
              (port: {
                protocol = "TCP";
                inherit port;
              })
              [
                443
                6443
              ];
        }
      ];
    };
  };
}
