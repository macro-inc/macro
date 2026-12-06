{ lib, l }:
let
  sel = extra: ''deployment_environment="$env"${extra}'';
  allocated = "computer_capacity_allocated";
  total = "computer_capacity_total";
  predicted = {
    data = "none";
    fidelity = "same";
    note = "Name predicted from the instrument: hosted runtime placement exports its OpenTelemetry metrics to the Datadog agent alone (crates/platform/macro_entrypoint), so Grafana has no series yet, even locally.";
  };
in
{
  uid = "computer-capacity-alerts";
  title = "Computer capacity alerts";
  source = "monitors/computer-capacity.ts";
  description = "How much of the computer fleet, and of each host, is sold: the units placement allocates against what the hosts offer.";
  variables = [
    (l.customVariable "env" "Environment" [
      "prod"
      "dev"
      "local"
    ])
  ];
  links = [
    (l.dashboard "Macro computers fleet" "macro-computers-fleet")
    (l.dashboard "Firecracker hosts: capacity" "macro-firecracker-capacity")
  ];
  rows = [
    {
      title = "Sold units";
      panels = [
        {
          title = "Computer fleet nearly sold out";
          unit = "percent";
          targets = [
            (l.prom "fleet" "100 * max(${allocated}{${sel '', scope="fleet", resource="sold_units"''}}) / max(${total}{${sel '', scope="fleet", resource="sold_units"''}})")
          ];
          thresholds = {
            critical = 85;
            warning = 70;
          };
          w = 12;
          status = predicted;
        }
        {
          title = "Computer host nearly sold out";
          unit = "percent";
          targets = [
            (l.prom "{{host}} {{host_id}}" "100 * max by (host_id, host) (${allocated}{${sel '', scope="host", resource="sold_units"''}}) / max by (host_id, host) (${total}{${sel '', scope="host", resource="sold_units"''}})")
          ];
          thresholds = {
            critical = 85;
            warning = 70;
          };
          w = 12;
          status = predicted;
        }
      ];
    }
    {
      title = "Allocation";
      panels = [
        {
          title = "Fleet units sold and capacity";
          targets = [
            (l.prom "{{resource}} sold" "max by (resource) (${allocated}{${sel '', scope="fleet"''}})")
            (l.prom "{{resource}} capacity" "max by (resource) (${total}{${sel '', scope="fleet"''}})")
          ];
          w = 12;
          status = predicted;
        }
        {
          title = "Resources sold per host";
          targets = [
            (l.prom "{{host}} {{resource}}" "max by (host, resource) (${allocated}{${sel '', scope="host"''}})")
          ];
          w = 12;
          status = predicted;
        }
      ];
    }
  ];
}
