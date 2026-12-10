# The cluster directory's commands, run as `nix run .#<name>` from it.
{ pkgs }:
let
  script = name: runtimeInputs: scriptWith name runtimeInputs { };
  scriptWith =
    name: runtimeInputs: runtimeEnv:
    pkgs.writeShellApplication {
      inherit name runtimeInputs runtimeEnv;
      text = builtins.readFile ./${name}.sh;
    };
  # What backfill-alb copies: the SLO load balancer series and, per service,
  # its target group and latency bound (slo/objectives.nix).
  albSeries =
    let
      slo = import ../../../../stacks/observability/nixos/grafana-provisioning/slo {
        inherit (pkgs) lib;
      };
    in
    pkgs.writeText "alb-series.json" (
      builtins.toJSON {
        inherit (slo.albMetrics) bucket job series;
        services = map (service: {
          inherit (service) service;
          inherit (service.alb) loadBalancer targetGroup;
          le = slo.secondsText service.latency.seconds;
          withinStatistic = slo.albMetrics.withinStatistic service.latency.seconds;
        }) slo.objectives.services;
      }
    );
  common = [
    pkgs.coreutils
    pkgs.git
    pkgs.findutils
  ];
  # kind 0.31 (nixos-26.05) can't create a v1.37 node: kubeadm dropped the
  # v1beta3 config it writes.
  kind = pkgs.kind.overrideAttrs (_: {
    version = "0.33.0";
    src = pkgs.fetchFromGitHub {
      owner = "kubernetes-sigs";
      repo = "kind";
      tag = "v0.33.0";
      hash = "sha256-exqO/KERw/SOv3dywcrm/DSHY37dfTOhQezg6Nroew0=";
    };
    vendorHash = "sha256-tRpylYpEGF6XqtBl7ESYlXKEEAt+Jws4x4VlUVW8SNI=";
  });
in
{
  render = script "render" (common ++ [ pkgs.rsync ]);
  check = script "check" (common ++ [ pkgs.diffutils ]);
  validate = script "validate" (
    common
    ++ [
      pkgs.kubeconform
      pkgs.yq-go
      pkgs.jq
      # promtool
      pkgs.prometheus.cli
    ]
  );
  backfill-alb = scriptWith "backfill-alb" (
    common
    ++ [
      pkgs.awscli2
      pkgs.curl
      pkgs.jq
      pkgs.kubectl
      pkgs.gnugrep
      # protoc and snzip build the remote-write request.
      pkgs.protobuf
      pkgs.snzip
    ]
  ) { ALB_SERIES = albSeries; };
  bootstrap = script "bootstrap" (
    common
    ++ [
      pkgs.awscli2
      pkgs.jq
      pkgs.kubectl
      pkgs.yq-go
    ]
  );
  kind-smoke = script "kind-smoke" (
    common
    ++ [
      kind
      pkgs.kubectl
      pkgs.docker-client
      pkgs.yq-go
      pkgs.jq
      pkgs.gnugrep
      pkgs.gawk
      pkgs.util-linux
    ]
  );
}
