# What the Connect folder's dashboards share (connect.nix, connector.nix):
# the environment picker, the links between them and the connector's
# selectors in each datasource.
{ lib }:
let
  dd = import ./datadog-dashboards/lib.nix { inherit lib; };
in
rec {
  service = "connector-service";

  # The folder's dashboards, by uid. Other agents and docs link to these.
  uids = {
    home = "connect-home";
    metrics = "connect-metrics";
    logs = "connect-logs";
    traces = "connect-traces";
  };

  # A dashboard's URL with the environment and time range carried over, for
  # text panels and panel links.
  to = uid: "/d/${uid}?var-env=\${env}&\${__url_time_range}";

  # Dev by default: it has data first (prod once Connect sends it).
  envVariable = {
    name = "env";
    label = "Environment";
    type = "custom";
    query = "dev,prod";
    options =
      map
        (v: {
          text = v;
          value = v;
          selected = v == "dev";
        })
        [
          "dev"
          "prod"
        ];
    current = {
      text = "dev";
      value = "dev";
    };
  };

  # Every Connect dashboard links to the others (they share the `connect`
  # tag), keeping the environment and time range.
  links = [
    {
      title = "Connect";
      type = "dashboards";
      tags = [ "connect" ];
      asDropdown = false;
      includeVars = true;
      keepTime = true;
    }
  ];

  # Loki: the service's lines in `env` ("$env" on a dashboard).
  logs = env: ''{service_name="${service}", deployment_environment="${env}"}'';
  # Tempo: its spans in `env`, and more conditions.
  spans =
    env: extra:
    ''{resource.service.name="${service}" && resource.deployment.environment="${env}"${extra}}'';

  # Explore on a TraceQL or LogQL query, over the dashboard's time range.
  exploreTraces =
    query:
    dd.explore dd.ds.tempo {
      datasource = dd.ds.tempo;
      queryType = "traceql";
      inherit query;
      limit = 50;
      tableType = "traces";
    };
  exploreLogs =
    expr:
    dd.explore dd.ds.loki {
      datasource = dd.ds.loki;
      inherit expr;
      queryType = "range";
    };
}
