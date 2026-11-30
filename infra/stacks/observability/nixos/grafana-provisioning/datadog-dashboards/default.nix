# Datadog's dashboards (infra/stacks/monitoring: `datadog.Dashboard` in
# monitors/*.ts and dashboards/*.ts) as provisioned Grafana dashboards, one
# file each, reading the same signals: derived and service metrics in Mimir,
# AWS in CloudWatch, log lines in Loki and spans in Tempo. Each panel links
# onward to the traces or log lines behind it.
#
# A file returns { uid, title, source, description, variables, links, rows },
# and optionally `from` (default now-6h) and `timezone` (default browser),
# with panels as `lib.nix` describes. `dashboards` here is what
# grafana-provisioning/default.nix provisions; MAPPING.md (rendered by
# mapping.nix through the observability cluster's flake) is what maps and what
# doesn't yet, panel by panel.
{ lib }:
let
  l = import ./lib.nix { inherit lib; };

  files = [
    ./harness-runtimes.nix
    ./ai-providers.nix
    ./macrodb.nix
    ./queues.nix
    ./redis.nix
    ./outlook-sync.nix
    ./routine-suggestions.nix
    ./web-performance.nix
    ./regressions.nix
    ./notification-retention.nix
    ./storage-pool.nix
    ./search-freshness.nix
    ./computer-capacity.nix
    ./firecracker.nix
  ];

  definitions = map (file: import file { inherit lib l; } // { file = baseNameOf file; }) files;

  # Datadog dashboards that an existing Grafana dashboard already replaces.
  covered = [
    {
      title = "Agent sessions: turns, cache, context";
      source = "monitors/agent-sessions.ts";
      by = "AI and agents (`macro-agents`, agents-dashboard.nix)";
      note = "Every panel of its Turns, Prompt cache and context, and Tools groups is on that dashboard, from the same derived metrics, plus model calls, cost and failed-turn traces. LLM observability is on hold, so nothing more is built for it.";
    }
  ];

  build = def: {
    inherit (def) uid title;
    description = "${def.description} Ported from Datadog's dashboard in infra/stacks/monitoring/${def.source}; what maps is in grafana-provisioning/datadog-dashboards/MAPPING.md.";
    schemaVersion = 39;
    version = 1;
    editable = false;
    graphTooltip = 1;
    tags = [
      "macro"
      "from-datadog"
    ];
    timezone = def.timezone or "browser";
    refresh = "1m";
    time = {
      from = def.from or "now-6h";
      to = "now";
    };
    templating.list = def.variables or [ ];
    links = (def.links or [ ]) ++ [
      {
        title = "Dashboards from Datadog";
        type = "dashboards";
        tags = [ "from-datadog" ];
        asDropdown = true;
        includeVars = false;
        keepTime = true;
      }
    ];
    panels = l.layout def.rows;
  };
in
{
  inherit definitions covered l;
  dashboards = map (def: {
    name = "${def.uid}.json";
    dashboard = build def;
  }) definitions;
}
