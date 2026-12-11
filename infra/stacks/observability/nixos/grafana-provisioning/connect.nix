# The Connect folder's home, logs and traces dashboards (connector.nix has
# "Connect / Metrics"). Home holds the headline numbers and routes to the
# others; every one has the environment picker and links to the rest,
# keeping the environment and time range (connect-lib.nix).
#
# The connector (connector-service) sends OTLP with `deployment.environment`
# dev or prod: logs are Loki's `service_name`/`deployment_environment`
# stream, with `detected_level` and the request's `span_http_route`; traces
# are Tempo's `resource.service.name`/`resource.deployment.environment`;
# HTTP numbers come from the span metrics (apm/lib.nix).
{ lib }:
let
  l = import ./apm/lib.nix { inherit lib; };
  c = import ./connect-lib.nix { inherit lib; };
  inherit (c) service uids to;
  inherit (l)
    at
    split
    whole
    target
    instant
    series
    stacked
    stat
    share
    orZero
    ;

  env = "$env";
  logs = c.logs env;

  # ---- Queries ----

  spanSel = ''service="${service}",deployment_environment="${env}",${l.served}'';
  spanRate =
    window: by: extra:
    "sum${
      lib.optionalString (by != "") " by (${by})"
    } (rate(${l.calls}{${spanSel}${extra}}[${window}]))";
  fivexxShare =
    window: by:
    let
      all = spanRate window by ",${l.http}";
    in
    share (orZero (spanRate window by ",${l.fivexx}") all) all;
  p95 =
    window: by:
    l.quantile "0.95" "sum${
      lib.optionalString (by != "") " by (${by})"
    } (rate(${l.latency}{${spanSel}}[${window}]))";
  runningTasks = ''count(count by (aws_ecs_task_arn) (last_over_time(ecs_task_cpu_utilized_None{job="${service}",deployment_environment="${env}"}[2m])))'';

  lokiTarget = refId: legendFormat: expr: {
    inherit refId legendFormat expr;
    datasource = l.loki;
  };
  lokiInstant =
    refId: legendFormat: expr:
    lokiTarget refId legendFormat expr // { queryType = "instant"; };

  # ---- Panels ----

  # A stat whose value opens `uid`.
  linkedStat =
    uid: title: description: unit: targets:
    lib.recursiveUpdate (stat title description unit targets) {
      fieldConfig.defaults.links = [
        {
          title = "Open";
          url = to uid;
        }
      ];
    };
  lokiStat =
    uid: title: description: expr:
    linkedStat uid title description "short" [ (lokiInstant "A" "" expr) ]
    // {
      datasource = l.loki;
    };
  bars =
    panel:
    lib.recursiveUpdate panel {
      fieldConfig.defaults.custom = {
        drawStyle = "bars";
        fillOpacity = 80;
        lineWidth = 1;
        stacking.mode = "normal";
      };
    };
  lokiBars =
    title: description: legend: expr:
    bars (
      series title description "short" [ (lokiTarget "A" legend expr) ]
      // {
        datasource = l.loki;
      }
    );
  logsPanel = title: description: expr: {
    type = "logs";
    datasource = l.loki;
    inherit title description;
    targets = [
      {
        refId = "A";
        datasource = l.loki;
        inherit expr;
      }
    ];
    options = {
      showTime = true;
      wrapLogMessage = true;
      sortOrder = "Descending";
      enableLogDetails = true;
      prettifyLogMessage = false;
    };
  };
  traces =
    title: description: query: links:
    l.traces title description query // { inherit links; };
  text = title: content: l.text content // { inherit title; };

  dashboardOf =
    {
      uid,
      title,
      description,
      variables ? [ ],
      links ? [ ],
      rows,
    }:
    {
      inherit uid title description;
      schemaVersion = 39;
      version = 1;
      editable = false;
      tags = [
        "macro"
        "connect"
      ];
      timezone = "browser";
      refresh = "1m";
      time = {
        from = "now-6h";
        to = "now";
      };
      links = c.links ++ links;
      templating.list = [ c.envVariable ] ++ variables;
      panels = l.layout rows;
    };

  # Explore searches the dashboards link to.
  errorTraces = c.spans env " && status=error";
  slowTraces = c.spans env " && kind=server && duration > $min_duration";
  recentTraces = c.spans env " && kind=server";

  # ---- Home ----

  home = dashboardOf {
    uid = uids.home;
    title = "Connect / Home";
    description = "Start here for the connector service (Macro Connect): headline numbers in the picked environment and the way into its metrics, logs and traces dashboards.";
    rows = [
      {
        title = "Now";
        lines = [
          (split 4 [
            (linkedStat uids.metrics "Requests"
              "Requests the service served per second, over the last 5 minutes (span metrics)."
              "reqps"
              [ (instant "A" "" (spanRate "5m" "" "")) ]
            )
            (lib.recursiveUpdate
              (linkedStat uids.metrics "5xx share" "Share of HTTP answers that were 5xx, over the last 5 minutes."
                "percentunit"
                [ (instant "A" "" (fivexxShare "5m" "")) ]
              )
              {
                fieldConfig.defaults.decimals = 2;
              }
            )
            (linkedStat uids.metrics "p95 latency"
              "95th percentile of server span duration, over the last 5 minutes."
              "s"
              [ (instant "A" "" (p95 "5m" "")) ]
            )
            (linkedStat uids.metrics "Running tasks"
              "ECS tasks whose sidecar reported task metrics in the last 2 minutes."
              "short"
              [ (instant "A" "" runningTasks) ]
            )
            (lokiStat uids.logs "Error log lines"
              "Error lines the service logged in the dashboard's time range."
              ''sum(count_over_time(${logs} | detected_level="error" [$__range]))''
            )
            (lokiStat uids.logs "Warning log lines"
              "Warning lines the service logged in the dashboard's time range."
              ''sum(count_over_time(${logs} | detected_level="warn" [$__range]))''
            )
          ])
        ];
      }
      {
        title = "Dashboards";
        lines = [
          (split 6 [
            (text "Metrics" ''
              ## [Connect / Metrics →](${to uids.metrics})

              Service health: requests, 5xx and latency by endpoint, the private API, OAuth answers, connects, the proxy, token refresh, security event delivery, vault and KMS, and ECS tasks. The alert rules link here.
            '')
            (text "Logs" ''
              ## [Connect / Logs →](${to uids.logs})

              Errors first: error and warning lines, the most frequent error messages, volume by level and route, and every line, filtered by level, route and text.
            '')
            (text "Traces" ''
              ## [Connect / Traces →](${to uids.traces})

              Error traces, slow requests and recent requests from Tempo, latency by endpoint with exemplars, and searches in Explore.
            '')
          ])
        ];
      }
      {
        title = "Over time";
        lines = [
          [
            (at 0 8 8 (
              stacked "Requests by endpoint" "" "reqps" [
                (target "A" "{{endpoint}}" (spanRate "$__rate_interval" "endpoint" ""))
              ]
            ))
            (at 8 8 8 (
              series "5xx share" "" "percentunit" [
                (target "A" "5xx" (fivexxShare "$__rate_interval" ""))
              ]
            ))
            (at 16 8 8 (
              lokiBars "Log lines by level" "" "{{detected_level}}"
                "sum by (detected_level) (count_over_time(${logs} [$__auto]))"
            ))
          ]
          (whole 9 (
            traces "Latest error traces" "The newest traces with an error in the connector." errorTraces [
              {
                title = "More on Connect / Traces";
                url = to uids.traces;
              }
            ]
          ))
        ];
      }
    ];
  };

  # ---- Logs ----

  # The level, route and text filters every log query applies.
  filters = ''| detected_level=~"$level" | span_http_route=~"$route" |~ "$search"'';
  filtered = "${logs} ${filters}";
  errorsOnly = ''${logs} | detected_level="error" | span_http_route=~"$route" |~ "$search"'';

  logsDashboard = dashboardOf {
    uid = uids.logs;
    title = "Connect / Logs";
    description = "The connector service's logs (Loki, service_name=connector-service): errors first, then volume by level and route, then every line. Filter by level, route and text.";
    variables = [
      (
        {
          name = "level";
          label = "Level";
          type = "custom";
          query = "error,warn,info,debug,trace";
        }
        // l.all
      )
      (
        {
          name = "route";
          label = "Route";
          type = "query";
          datasource = l.loki;
          query = {
            refId = "LokiVariableQueryEditor-VariableQuery";
            type = 1;
            label = "span_http_route";
            stream = c.logs env;
          };
          definition = "label_values(${c.logs env}, span_http_route)";
          refresh = 2;
          sort = 1;
        }
        // l.all
      )
      {
        name = "search";
        label = "Text (regex)";
        type = "textbox";
        query = "";
      }
    ];
    links = [
      {
        title = "Logs in Explore";
        type = "link";
        url = c.exploreLogs filtered;
        keepTime = false;
      }
    ];
    rows = [
      {
        title = "Errors";
        lines = [
          [
            (at 0 4 8 (
              lokiStat uids.logs "Errors in range" "Error lines in the time range, on the picked routes and text."
                "sum(count_over_time(${errorsOnly} [$__range]))"
            ))
            (at 4 4 8 (
              lokiStat uids.logs "Warnings in range"
                "Warning lines in the time range, on the picked routes and text."
                ''sum(count_over_time(${logs} | detected_level="warn" | span_http_route=~"$route" |~ "$search" [$__range]))''
            ))
            (at 8 16 8 (
              lokiBars "Errors by route"
                "Error lines over time, by the request's route (blank: outside a request, such as scheduled rounds)."
                "{{span_http_route}}"
                "sum by (span_http_route) (count_over_time(${errorsOnly} [$__auto]))"
            ))
          ]
          [
            (at 0 8 10 {
              type = "table";
              datasource = l.loki;
              title = "Top error messages";
              description = "The most frequent error messages in the time range.";
              targets = [
                (lokiInstant "A" ""
                  ''topk(15, sum by (message) (count_over_time(${errorsOnly} | json message="message" [$__range])))''
                )
              ];
              transformations = [
                {
                  id = "organize";
                  options = {
                    excludeByName.Time = true;
                    renameByName.Value = "Lines";
                  };
                }
              ];
              options = {
                showHeader = true;
                cellHeight = "sm";
                sortBy = [
                  {
                    displayName = "Lines";
                    desc = true;
                  }
                ];
              };
            })
            (at 8 16 10 (
              logsPanel "Errors and warnings"
                "Error and warning lines, newest first. A line's trace id opens its trace."
                ''${logs} | detected_level=~"error|warn" | span_http_route=~"$route" |~ "$search"''
            ))
          ]
        ];
      }
      {
        title = "Volume";
        lines = [
          (split 8 [
            (lokiBars "Volume by level" "" "{{detected_level}}"
              "sum by (detected_level) (count_over_time(${filtered} [$__auto]))"
            )
            (lokiBars "Volume by route" "" "{{span_http_route}}"
              "sum by (span_http_route) (count_over_time(${filtered} [$__auto]))"
            )
          ])
        ];
      }
      {
        title = "All lines";
        lines = [
          (whole 16 (
            logsPanel "Logs"
              "Every line on the picked levels, routes and text, newest first. `connector.oauth` lines are one per OAuth answer."
              filtered
          ))
        ];
      }
    ];
  };

  # ---- Traces ----

  tracesDashboard = dashboardOf {
    uid = uids.traces;
    title = "Connect / Traces";
    description = "The connector service's traces (Tempo, resource.service.name=connector-service): errors, slow and recent requests, latency by endpoint with exemplars, and searches in Explore.";
    variables = [
      {
        name = "min_duration";
        label = "Slow is over";
        type = "custom";
        query = "500ms,1s,2s,5s";
        options =
          map
            (v: {
              text = v;
              value = v;
              selected = v == "1s";
            })
            [
              "500ms"
              "1s"
              "2s"
              "5s"
            ];
        current = {
          text = "1s";
          value = "1s";
        };
      }
    ];
    links = [
      {
        title = "Traces in Explore";
        type = "link";
        url = c.exploreTraces (c.spans env "");
        keepTime = false;
      }
    ];
    rows = [
      {
        title = "Find a trace";
        lines = [
          (split 4 [
            (text "Error traces in Explore" "### [Error traces →](${c.exploreTraces errorTraces})")
            (text "Slow requests in Explore" "### [Slow requests →](${c.exploreTraces slowTraces})")
            (text "All requests in Explore" "### [All requests →](${c.exploreTraces recentTraces})")
            (text "Error logs" "### [Error logs →](${to uids.logs}&var-level=error)")
          ])
        ];
      }
      {
        title = "Traces";
        lines = [
          (split 10 [
            (traces "Error traces" "The newest traces with an error in the connector." errorTraces [
              {
                title = "In Explore";
                url = c.exploreTraces errorTraces;
              }
            ])
            (traces "Slow requests" "The newest requests it served that took longer than the picked duration."
              slowTraces
              [
                {
                  title = "In Explore";
                  url = c.exploreTraces slowTraces;
                }
              ]
            )
          ])
          (whole 10 (
            traces "Recent requests" "The newest requests it served." recentTraces [
              {
                title = "In Explore";
                url = c.exploreTraces recentTraces;
              }
            ]
          ))
        ];
      }
      {
        title = "Latency (span metrics; exemplars open a trace)";
        lines = [
          (split 8 [
            (series "p95 latency by endpoint"
              "95th percentile of server span duration. A dot is an exemplar: click it for its trace."
              "s"
              [
                (l.withExemplars (target "A" "{{endpoint}}" (p95 "$__rate_interval" "endpoint")))
              ]
            )
            (series "5xx share by endpoint" "" "percentunit" [
              (target "A" "{{endpoint}}" (fivexxShare "$__rate_interval" "endpoint"))
            ])
          ])
        ];
      }
    ];
  };
in
{
  inherit home;
  logs = logsDashboard;
  traces = tracesDashboard;
}
