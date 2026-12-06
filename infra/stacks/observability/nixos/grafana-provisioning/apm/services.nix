# Every service of an environment, as Datadog's APM service list: what each
# serves, how often it fails and how fast, linking to its service page
# (./service.nix).
{ lib }:
let
  l = import ./lib.nix { inherit lib; };
  deploys = import ./deploys.nix { inherit lib; };
  inherit (l)
    calls
    latency
    served
    errored
    fivexx
    http
    perStep
    perRange
    quantile
    busy
    share
    orZero
    target
    series
    stacked
    table
    split
    at
    ;

  env = ''deployment_environment="$env"'';
  serving = [
    env
    served
  ];
  # The share of what `base` matches that also matches `extra`.
  failing =
    base: extra:
    share (orZero (perRange "service" calls (base ++ [ extra ])) (perRange "service" calls base)) (
      perRange "service" calls base
    );

  rows = [
    {
      title = "Services";
      lines = [
        [
          (at 0 24 14 (table {
            title = "Services";
            description = "What each service served over the range: requests and messages it handled. 5xx is a share of the requests with an HTTP status; a service that only calls out or works on its own is not listed. Click a service for its page.";
            key = [ "service" ];
            sortBy = "Requests/s";
            columns = [
              {
                refId = "A";
                title = "Requests/s";
                unit = "reqps";
                expr = perRange "service" calls serving;
              }
              {
                refId = "B";
                title = "5xx";
                unit = "percentunit";
                expr = failing (serving ++ [ http ]) fivexx;
              }
              {
                refId = "C";
                title = "Error spans";
                unit = "percentunit";
                expr = failing serving errored;
              }
              {
                refId = "D";
                title = "p50";
                unit = "s";
                expr = quantile "0.5" (perRange "service" latency serving);
              }
              {
                refId = "E";
                title = "p95";
                unit = "s";
                expr = quantile "0.95" (perRange "service" latency serving);
              }
              {
                refId = "F";
                title = "p99";
                unit = "s";
                expr = quantile "0.99" (perRange "service" latency serving);
              }
              {
                refId = "G";
                title = "In flight";
                unit = "short";
                expr = busy "service" "$__range" serving;
              }
            ];
            links = [
              {
                field = "service";
                title = "Open the service page";
                url = "/d/apm-service?var-env=$env&var-service=\${__value.raw}&\${__url_time_range}";
              }
            ];
          }))
        ]
        (split 8 [
          (stacked "Requests by service" "" "reqps" [
            (target "A" "{{service}}" (perStep "service" calls serving))
          ])
          (series "5xx by service" "Served requests answered with a 5xx, per second." "reqps" [
            (target "A" "{{service}}" (perStep "service" calls (serving ++ [ fivexx ])))
          ])
          (series "p95 by service" "" "s" [
            (l.withExemplars (target "A" "{{service}}" (quantile "0.95" (perStep "service" latency serving))))
          ])
        ])
      ];
    }
    {
      title = "Service graph";
      lines = [
        [
          (at 0 24 18 {
            type = "nodeGraph";
            datasource = l.tempo;
            title = "Service graph";
            description = "Every call between services, from every span. Click a node for its metrics and traces.";
            targets = [
              {
                refId = "A";
                datasource = l.tempo;
                queryType = "serviceMap";
                serviceMapQuery = ''{deployment_environment="$env"}'';
              }
            ];
          })
        ]
      ];
    }
  ];
in
{
  uid = "apm-services";
  title = "Services";
  schemaVersion = 39;
  version = 1;
  editable = false;
  tags = [
    "macro"
    "apm"
  ];
  timezone = "browser";
  refresh = "1m";
  time = {
    from = "now-3h";
    to = "now";
  };
  description = "Every traced service of an environment: rate, errors and latency, from span metrics over every span, with deploys marked. Open one for its page.";
  annotations.list = [
    (deploys.annotation {
      service = ".+";
      env = "$env";
    })
  ];
  templating.list = [ l.envVariable ];
  panels = l.layout rows;
}
