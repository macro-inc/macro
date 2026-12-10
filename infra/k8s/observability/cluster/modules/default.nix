# Everything the cluster runs. `env/<name>.nix` sets the facts that differ per
# cluster (`macro.cluster`); each module below is one or more Argo CD
# applications.
{
  imports = [
    ./cluster.nix
    ./platform
    ./backends
    # Each is its own application in the `observability` namespace and brings
    # its own NetworkPolicies (see platform/observability-namespace.nix).
    ./grafana.nix
    ./ingest.nix
    ./derived-metrics
    ./cloudwatch-metrics
    ./sampler
    ./edge.nix
    # Its own application in the `forgejo` namespace.
    ./forgejo.nix
    # Forgejo Actions runners: KEDA, the cluster autoscaler and the runners.
    ./forgejo-runners
    # The Tailscale operator: Forgejo's SSH on a tailnet.
    ./tailscale.nix
  ];
}
