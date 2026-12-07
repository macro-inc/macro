# One service, as Datadog APM's service page shows it and more: its health,
# endpoints, the calls it makes and its own work, the services around it, its
# ECS tasks, logs, versions and deploys. Linked as
# /d/apm-service?var-env=<env>&var-service=<service> (Prod alerts, the
# services overview). `endpoint` narrows what the service serves; calls and
# internal work are not attributed to an endpoint.
{ lib }:
let
  l = import ./lib.nix { inherit lib; };
  deploys = import ./deploys.nix { inherit lib; };
  inherit (l)
    calls
    latency
    served
    outbound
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
    instant
    withExemplars
    series
    stacked
    dashed
    stat
    table
    traces
    split
    at
    ;

  env = ''deployment_environment="$env"'';
  svc = ''service="$service"'';
  ep = ''endpoint=~"$endpoint"'';
  serving = [
    svc
    env
    served
    ep
  ];
  calling = [
    svc
    env
    outbound
  ];
  working = [
    svc
    env
  ];
  inherit (l) operationCalls operationLatency busyIn;

  # The name the service's ECS tasks and logs go by, where it is not the
  # span service name (`workload`, a hidden variable).
  workloads = {
    "search-processing-service" = "search-processing";
  };
  workload = lib.foldl' (
    inner: from: ''label_replace(${inner}, "n", "${workloads.${from}}", "n", "${from}")''
  ) ''label_replace(vector(1), "n", "$service", "", "")'' (lib.attrNames workloads);

  ecs = ''deployment_environment="$env",job="$workload"'';
  task = expr: ''label_replace(${expr}, "task", "$1", "aws_ecs_task_arn", ".*/(.{8}).*")'';
  tasks = metric: "count by (aws_ecs_task_arn) (${metric}{${ecs}})";

  quantiles =
    by: window: parts: legend:
    map
      (
        q:
        withExemplars (
          target "p${q}" "p${q}${legend}" (
            quantile "0.${q}" "sum by (${by}) (${l.rate window latency parts})"
          )
        )
      )
      [
        "50"
        "95"
        "99"
      ];

  # A share of the requests with an HTTP status: messages and spans without a
  # response would dilute it.
  answered = serving ++ [ http ];
  share5xx =
    by:
    share (orZero (perRange by calls (answered ++ [ fivexx ])) (perRange by calls answered)) (
      perRange by calls answered
    );
  servedErrors = orZero (perRange "endpoint" calls (serving ++ [ errored ])) (
    perRange "endpoint" calls serving
  );

  callsTable = parts: [
    {
      refId = "A";
      title = "Calls/s";
      unit = "reqps";
      expr = perRange "peer, endpoint" calls parts;
    }
    {
      refId = "B";
      title = "Errors";
      unit = "percentunit";
      expr = share (orZero (perRange "peer, endpoint" calls (parts ++ [ errored ])) (
        perRange "peer, endpoint" calls parts
      )) (perRange "peer, endpoint" calls parts);
    }
    {
      refId = "C";
      title = "p50";
      unit = "s";
      expr = quantile "0.5" (perRange "peer, endpoint" latency parts);
    }
    {
      refId = "D";
      title = "p95";
      unit = "s";
      expr = quantile "0.95" (perRange "peer, endpoint" latency parts);
    }
    {
      refId = "E";
      title = "Time spent";
      unit = "percentunit";
      expr = share (busy "peer, endpoint" "$__range" parts) "scalar(${busy "" "$__range" parts})";
    }
  ];

  # Service graph edges. An edge carries its server's environment; one between
  # two environments also names its client's (`client_environment`). Each
  # selector says which label holds the other side's environment, so a row
  # links to that side's page in its own environment.
  callers = [
    {
      selector = ''{server="$service",deployment_environment="$env",client_environment=""}'';
      other = "deployment_environment";
    }
    {
      selector = ''{server="$service",deployment_environment="$env",client_environment!=""}'';
      other = "client_environment";
    }
  ];
  callees = [
    {
      selector = ''{client="$service",deployment_environment="$env",client_environment=""}'';
      other = "deployment_environment";
    }
    {
      selector = ''{client="$service",client_environment="$env"}'';
      other = "deployment_environment";
    }
  ];

  graphTable =
    {
      title,
      description,
      side,
      selectors,
      seconds,
    }:
    let
      any =
        metric:
        lib.concatMapStringsSep " or " (
          s:
          ''label_replace(rate(${metric}${s.selector}[$__range]), "environment", "$1", "${s.other}", "(.*)")''
        ) selectors;
      over = metric: "sum by (${side}, environment) (${any metric})";
    in
    table {
      inherit title description;
      key = [
        side
        "environment"
      ];
      sortBy = "Requests/s";
      columns = [
        {
          refId = "A";
          title = "Requests/s";
          unit = "reqps";
          expr = over "traces_service_graph_request_total";
        }
        {
          refId = "B";
          title = "Failed";
          unit = "percentunit";
          expr = share (orZero (over "traces_service_graph_request_failed_total") (over "traces_service_graph_request_total")) (
            over "traces_service_graph_request_total"
          );
        }
        {
          refId = "C";
          title = "p95";
          unit = "s";
          expr = "histogram_quantile(0.95, sum by (${side}, environment, le) (${any "${seconds}_bucket"}))";
        }
      ];
      links = [
        {
          field = side;
          title = "Open ${side}";
          url = "/d/apm-service?var-env=\${__data.fields.environment}&var-service=\${__value.raw}&\${__url_time_range}";
        }
      ];
    };

  rows = [
    {
      title = "Health";
      lines = [
        (split 4 [
          (stat "Requests/s" "Requests and messages the service handled, per second over the range." "reqps" [
            (instant "A" "" (perRange "" calls serving))
          ])
          (stat "5xx" "Share of served requests with an HTTP status that were answered with a 5xx."
            "percentunit"
            [
              (instant "A" "" (share5xx ""))
            ]
          )
          (stat "Error spans"
            "Share of served spans with status ERROR. A Rust server span is ERROR on any `error!` inside it, so this counts more than 5xx."
            "percentunit"
            [
              (instant "A" "" (
                share (orZero (perRange "" calls (serving ++ [ errored ])) (perRange "" calls serving)) (
                  perRange "" calls serving
                )
              ))
            ]
          )
          (stat "p50" "" "s" [ (instant "A" "" (quantile "0.5" (perRange "" latency serving))) ])
          (stat "p95" "" "s" [ (instant "A" "" (quantile "0.95" (perRange "" latency serving))) ])
          (stat "p99" "" "s" [ (instant "A" "" (quantile "0.99" (perRange "" latency serving))) ])
        ])
      ];
    }
    {
      title = "Requests";
      lines = [
        (split 8 [
          (stacked "Requests by endpoint" "The ten busiest endpoints, per second." "reqps" [
            (target "A" "{{endpoint}}" "topk(10, ${perStep "endpoint" calls serving})")
          ])
          (series "Errors"
            "Served requests answered 4xx or 5xx, by status, and served spans with status ERROR."
            "reqps"
            [
              (target "A" "{{http_response_status_code}}" (
                perStep "http_response_status_code" calls (serving ++ [ ''http_response_status_code=~"[45].."'' ])
              ))
              (target "B" "error spans" (perStep "" calls (serving ++ [ errored ])))
            ]
          )
          (
            series "Latency" "Of served requests. Points are exemplars: click one for its trace." "s" (
              quantiles "" "$__rate_interval" serving ""
              ++ [
                (target "W" "p95 a week ago" (
                  quantile "0.95" "sum(rate(${latency}${l.sel serving}[$__rate_interval] offset 1w))"
                ))
              ]
            )
            // {
              fieldConfig = (series "" "" "s" [ ]).fieldConfig // {
                overrides = [
                  (dashed {
                    id = "byName";
                    options = "p95 a week ago";
                  })
                ];
              };
            }
          )
        ])
        (split 8 [
          {
            type = "heatmap";
            datasource = l.prometheus;
            title = "Latency distribution";
            description = "Every served request, from the native histogram.";
            targets = [
              (
                target "A" "" "sum(${l.rate "$__rate_interval" latency serving})"
                // {
                  format = "heatmap";
                }
              )
            ];
            options = {
              calculate = false;
              yAxis = {
                unit = "s";
                axisPlacement = "left";
              };
              color = {
                mode = "scheme";
                scheme = "Blues";
                steps = 64;
              };
              cellGap = 0;
              tooltip = {
                mode = "single";
                yHistogram = true;
              };
              exemplars.color = "rgba(255,0,255,0.7)";
            };
          }
          (series "p95 by endpoint" "The ten slowest endpoints at p95." "s" [
            (target "A" "{{endpoint}}" "topk(10, ${quantile "0.95" (perStep "endpoint" latency serving)})")
          ])
          (stacked "Time spent by endpoint"
            "Seconds of requests in flight per second: where the service's serving time goes."
            "s"
            [
              (target "A" "{{endpoint}}" "topk(10, ${busy "endpoint" "$__rate_interval" serving})")
            ]
          )
        ])
      ];
    }
    {
      title = "Endpoints";
      lines = [
        [
          (at 0 24 12 (table {
            title = "Endpoints";
            description = "Over the selected range. An endpoint is a method and route, a consumed topic or queue, or a span name. Click one to narrow the page to it.";
            key = [ "endpoint" ];
            sortBy = "Requests/s";
            columns = [
              {
                refId = "A";
                title = "Requests/s";
                unit = "reqps";
                expr = perRange "endpoint" calls serving;
              }
              {
                refId = "B";
                title = "5xx";
                unit = "percentunit";
                expr = share5xx "endpoint";
              }
              {
                refId = "C";
                title = "Error spans";
                unit = "percentunit";
                expr = share servedErrors (perRange "endpoint" calls serving);
              }
              {
                refId = "D";
                title = "p50";
                unit = "s";
                expr = quantile "0.5" (perRange "endpoint" latency serving);
              }
              {
                refId = "E";
                title = "p95";
                unit = "s";
                expr = quantile "0.95" (perRange "endpoint" latency serving);
              }
              {
                refId = "F";
                title = "p99";
                unit = "s";
                expr = quantile "0.99" (perRange "endpoint" latency serving);
              }
              {
                refId = "G";
                title = "Time spent";
                unit = "percentunit";
                expr = share (busy "endpoint" "$__range" serving) "scalar(${busy "" "$__range" serving})";
              }
            ];
            links = [
              {
                field = "endpoint";
                title = "Narrow to this endpoint";
                url = "/d/apm-service?var-env=$env&var-service=$service&var-endpoint=\${__value.raw}&\${__url_time_range}";
              }
            ];
          }))
        ]
      ];
    }
    {
      title = "Calls it makes";
      collapsed = true;
      lines = [
        [
          (at 0 24 10 (table {
            title = "Downstream";
            description = "HTTP calls, database and cache calls, and messages it publishes, over the range. `peer` is who it calls: a service, a database, a host, or the span's name when it names neither. Time spent is the share of all its calls' time.";
            key = [
              "peer"
              "endpoint"
            ];
            sortBy = "Time spent";
            columns = callsTable calling;
          }))
        ]
        (split 8 [
          (stacked "Calls by peer" "" "reqps" [ (target "A" "{{peer}}" (perStep "peer" calls calling)) ])
          (series "p95 by peer" "" "s" [
            (withExemplars (target "A" "{{peer}}" (quantile "0.95" (perStep "peer" latency calling))))
          ])
          (series "Errors by peer" "Calls whose span ended in an error, per second." "reqps" [
            (target "A" "{{peer}}" (perStep "peer" calls (calling ++ [ errored ])))
          ])
        ])
      ];
    }
    {
      title = "Where the time goes";
      collapsed = true;
      lines = [
        (split 10 [
          (stacked "Time spent by kind"
            "Seconds of spans in flight per second, by span kind: serving, calling out, and its own work. Spans nest, so the kinds overlap."
            "s"
            [
              (target "A" "{{span_kind}}" (
                busy "span_kind" "$__rate_interval" [
                  svc
                  env
                ]
              ))
            ]
          )
          (table {
            title = "Its own work";
            description = "Internal spans (functions and steps the service traces), over the range, by time spent.";
            key = [ "endpoint" ];
            sortBy = "Time spent";
            columns = [
              {
                refId = "A";
                title = "Calls/s";
                unit = "reqps";
                expr = perRange "endpoint" operationCalls working;
              }
              {
                refId = "B";
                title = "Errors";
                unit = "percentunit";
                expr = share (orZero (perRange "endpoint" operationCalls (working ++ [ errored ])) (
                  perRange "endpoint" operationCalls working
                )) (perRange "endpoint" operationCalls working);
              }
              {
                refId = "C";
                title = "p95";
                unit = "s";
                expr = quantile "0.95" (perRange "endpoint" operationLatency working);
              }
              {
                refId = "D";
                title = "Time spent";
                unit = "percentunit";
                expr =
                  share (busyIn operationLatency "endpoint" "$__range" working)
                    "scalar(${busyIn operationLatency "" "$__range" working})";
              }
            ];
          })
        ])
      ];
    }
    {
      title = "Services around it";
      collapsed = true;
      lines = [
        [
          (at 0 12 14 {
            type = "nodeGraph";
            datasource = l.tempo;
            title = "Service graph";
            description = "Who calls it and whom it calls, from every span. Click a node for its metrics and traces.";
            targets = [
              {
                refId = "A";
                datasource = l.tempo;
                queryType = "serviceMap";
                serviceMapQuery = map (s: s.selector) (callees ++ callers);
              }
            ];
          })
          (at 12 12 7 (graphTable {
            title = "Callers";
            description = "Services and clients that call it (`user` is a request from outside any traced service), over the range.";
            side = "client";
            selectors = callers;
            seconds = "traces_service_graph_request_server_seconds";
          }))
          (at 12 12 7 (graphTable {
            title = "Callees";
            description = "Services, databases and queues it calls, over the range, including those in another environment.";
            side = "server";
            selectors = callees;
            seconds = "traces_service_graph_request_client_seconds";
          }))
        ]
      ];
    }
    {
      title = "ECS tasks";
      collapsed = true;
      lines = [
        (split 8 [
          (series "CPU by task" "Of the task's reserved CPU." "percent" [
            (target "A" "{{task}}" (
              task "100 * sum by (aws_ecs_task_arn) (ecs_task_cpu_utilized_None{${ecs}}) / sum by (aws_ecs_task_arn) (ecs_task_cpu_reserved_None{${ecs}})"
            ))
          ])
          (series "Memory by task" "Of the task's reserved memory." "percent" [
            (target "A" "{{task}}" (
              task "100 * sum by (aws_ecs_task_arn) (ecs_task_memory_utilized_Megabytes{${ecs}}) / sum by (aws_ecs_task_arn) (ecs_task_memory_reserved_Megabytes{${ecs}})"
            ))
          ])
          (
            series "Tasks"
              "Running tasks, and tasks that started in each step: a deploy, scaling, or a task replaced after a crash."
              "short"
              [
                (target "A" "running" "count(${tasks "ecs_task_cpu_utilized_None"})")
                (target "B" "started" (
                  "count(${tasks "ecs_task_cpu_utilized_None"} unless ${
                    lib.replaceStrings [ "})" ] [ "} offset 5m)" ] (tasks "ecs_task_cpu_utilized_None")
                  })"
                ))
              ]
            // {
              interval = "5m";
            }
          )
        ])
      ];
    }
    {
      title = "ECS service (CloudWatch)";
      # Numbered last: its panels had no ids before the other rows were
      # collapsed, and the ids after it stay what saved links hold.
      lateIds = true;
      collapsed = true;
      lines = [
        (split 8 (
          map
            (metric: {
              type = "timeseries";
              datasource = l.cloudwatch;
              title = "${metric}";
              description = "AWS/ECS, for every environment, including those whose tasks don't send metrics here yet. Matches ECS services whose name contains the service's, word for word (`email-service` also shows `email-service-pubsub-workers`), in clusters whose name has the environment as a word.";
              targets = [
                {
                  refId = "A";
                  datasource = l.cloudwatch;
                  region = "us-east-1";
                  queryMode = "Metrics";
                  metricQueryType = 0;
                  metricEditorMode = 1;
                  statistic = "Average";
                  id = "";
                  expression = ''SEARCH('{AWS/ECS,ClusterName,ServiceName} MetricName="${metric}" ServiceName=$workload ClusterName=$env', 'Average', 300)'';
                  label = "\${PROP('Dim.ServiceName')}";
                }
              ];
              fieldConfig.defaults = {
                unit = "percent";
                min = 0;
              };
            })
            [
              "CPUUtilization"
              "MemoryUtilization"
            ]
        ))
      ];
    }
    {
      title = "Versions";
      collapsed = true;
      lines = [
        (split 7 [
          (stacked "Requests by version"
            "Every span of the service, by `service.version`; only services that set it appear."
            "reqps"
            [
              (target "A" "{{service_version}}"
                "sum by (service_version) (rate(traces_versions_calls_total{${svc},${env}}[$__rate_interval]))"
              )
            ]
          )
          (series "Error spans by version" "Share of each version's spans with status ERROR." "percentunit" [
            (target "A" "{{service_version}}" (
              let
                all = "sum by (service_version) (rate(traces_versions_calls_total{${svc},${env}}[$__rate_interval]))";
              in
              share (orZero "sum by (service_version) (rate(traces_versions_calls_total{${svc},${env},${errored}}[$__rate_interval]))" all) all
            ))
          ])
        ])
      ];
    }
    {
      title = "Traces";
      collapsed = true;
      lines = [
        (split 9 [
          (traces "Errors"
            "The latest traces with an error in this service. Prod keeps every error, and dev every trace, while the service stays within its sampling budget."
            ''{resource.service.name="$service" && .deployment.environment="$env" && status=error}''
          )
          (traces "Slow requests"
            "The latest requests it served that took a second or more. Prod keeps every server request of a second or more, and dev every trace, while the service stays within its sampling budget."
            ''{resource.service.name="$service" && .deployment.environment="$env" && (kind=server || kind=consumer) && duration > 1s}''
          )
        ])
      ];
    }
    {
      title = "Logs";
      collapsed = true;
      lines = [
        [
          (at 0 24 6 {
            type = "timeseries";
            datasource = l.loki;
            title = "Logs by level";
            targets = [
              {
                refId = "A";
                datasource = l.loki;
                expr = ''sum by (detected_level) (count_over_time({service_name="$workload", deployment_environment="$env"} [$__auto]))'';
                legendFormat = "{{detected_level}}";
              }
            ];
            fieldConfig.defaults.custom = {
              drawStyle = "bars";
              fillOpacity = 80;
              stacking.mode = "normal";
            };
          })
        ]
        [
          (at 0 24 12 {
            type = "logs";
            datasource = l.loki;
            title = "Logs";
            description = "Newest first. Filter with the search box; a line's trace id opens its trace.";
            targets = [
              {
                refId = "A";
                datasource = l.loki;
                expr = ''{service_name="$workload", deployment_environment="$env"} |~ "$search"'';
              }
            ];
            options = {
              showTime = true;
              wrapLogMessage = true;
              sortOrder = "Descending";
              enableLogDetails = true;
              prettifyLogMessage = false;
            };
          })
        ]
      ];
    }
  ];
in
{
  uid = "apm-service";
  title = "Service";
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
  description = "One service: health, endpoints, calls, its own work, the services around it, ECS tasks, versions, traces and logs, with deploys marked. Span metrics count every span, before trace sampling (infra/k8s/observability/cluster README, \"Trace sampling\").";
  links = [
    {
      title = "All services";
      type = "link";
      url = "/d/apm-services?var-env=$env";
      keepTime = true;
    }
  ];
  annotations.list = [
    {
      builtIn = 1;
      datasource = {
        type = "grafana";
        uid = "-- Grafana --";
      };
      enable = true;
      hide = true;
      iconColor = "rgba(0, 211, 255, 1)";
      name = "Annotations & Alerts";
      type = "dashboard";
    }
    (deploys.annotation {
      service = "$service";
      env = "$env";
    })
  ];
  # Every panel waits for the variables it uses, and a variable for those it
  # reads. Only `endpoint`, whose routes come and go with the range, looks up
  # again when the time range changes; the environments, services and the
  # workload name load once with the page, so a range change waits on one
  # lookup, not three.
  templating.list = [
    (l.envVariable // { refresh = 1; })
    (
      l.queryVariable "service" "Service"
        ''label_values(${calls}{deployment_environment="$env"}, service)''
      // {
        refresh = 1;
      }
    )
    (
      l.queryVariable "endpoint" "Endpoint"
        ''label_values(${calls}{deployment_environment="$env",service="$service",${served}}, endpoint)''
      // l.all
    )
    (
      l.queryVariable "workload" "ECS service and logs" "query_result(${workload})"
      // {
        regex = ''/n="([^"]+)"/'';
        hide = 2;
        refresh = 1;
      }
    )
    {
      name = "search";
      label = "Log search";
      type = "textbox";
      query = "";
    }
  ];
  panels = l.layout rows;
}
