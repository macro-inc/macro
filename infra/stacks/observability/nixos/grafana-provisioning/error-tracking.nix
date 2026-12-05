# Error tracking: Datadog's Error Tracking for the backend. The observability
# cluster's derived-metrics count every error span and error log record of a
# backend service by issue (service, operation, error type, message without
# its values), and Mimir's ruler records each issue's counts and when it was
# first and last seen (infra/k8s/observability/cluster/modules/derived-metrics/
# errors.nix). This is the dashboard over those series, two alert rules per
# environment, in shadow like the Datadog ports (a new issue, and an issue
# that spikes), and one on the series the metric makes.
#
# The series are recorded, not raw: `macro:error_tracking_events:sum5m` (events
# per 5 minutes), and `macro:error_tracking_issue:first_seen_*` and
# `last_seen_*` (seconds).
{ lib }:
let
  uid = "macro-errors";
  prometheus = {
    type = "prometheus";
    uid = "prometheus";
  };
  loki = {
    type = "loki";
    uid = "loki";
  };
  tempo = {
    type = "tempo";
    uid = "tempo";
  };

  sum5m = "macro:error_tracking_events:sum5m";
  firstSeen = "macro:error_tracking_issue:first_seen_timestamp_seconds";
  lastSeen = "macro:error_tracking_issue:last_seen_timestamp_seconds";
  started = "macro:error_tracking:started_timestamp_seconds";
  serviceStarted = "macro:error_tracking_service:started_timestamp_seconds";

  # An issue's labels: what the table shows and the alerts carry.
  issueLabels = "deployment_environment, service, source, operation, error_type, message, search, issue";

  # ---- Dashboard ----

  filters = ''deployment_environment="$env",service=~"$service",source=~"$source",message=~"(?i).*$text.*"'';
  inRange = "sum by (${issueLabels}) (sum_over_time(${sum5m}{${filters}}[$__range]))";
  # The selected issue.
  selected = ''deployment_environment="$env",issue="$issue"'';

  target = refId: legendFormat: expr: {
    inherit refId legendFormat expr;
    datasource = prometheus;
  };
  instant =
    refId: expr:
    target refId "" expr
    // {
      instant = true;
      range = false;
      format = "table";
    };

  stat = title: description: targets: {
    type = "stat";
    datasource = prometheus;
    inherit title description targets;
    fieldConfig.defaults = {
      unit = "short";
      noValue = "0";
      color = {
        mode = "fixed";
        fixedColor = "text";
      };
    };
    options = {
      colorMode = "value";
      graphMode = "none";
      reduceOptions.calcs = [ "lastNotNull" ];
    };
  };

  bars = title: description: targets: {
    type = "timeseries";
    datasource = prometheus;
    interval = "5m";
    inherit title description targets;
    fieldConfig.defaults = {
      unit = "short";
      min = 0;
      custom = {
        drawStyle = "bars";
        lineWidth = 0;
        fillOpacity = 80;
        stacking.mode = "normal";
      };
    };
    options = {
      tooltip = {
        mode = "multi";
        sort = "desc";
      };
      legend = {
        displayMode = "list";
        placement = "bottom";
      };
    };
  };

  issueLink = {
    title = "Show this issue's logs and traces";
    url = "/d/${uid}/error-tracking?\${__url_time_range}&var-env=\${env}&var-issue=\${__data.fields.issue}";
  };

  issues = {
    type = "table";
    datasource = prometheus;
    title = "Issues";
    description = "Every issue with an event in the range, most events first. A message has its values taken out (<n>, <uuid>, <hex>, <url>, <email>, '<str>'). A span error counts once for each span it fails, so an error that fails three nested spans is three issues, one per operation. Click a message for its logs and traces.";
    interval = "5m";
    targets = [
      (instant "A" inRange)
      (instant "B" "1000 * max by (${issueLabels}) (last_over_time(${firstSeen}{${filters}}[$__range])) and on (issue) (${inRange})")
      (instant "C" "1000 * max by (${issueLabels}) (max_over_time(${lastSeen}{${filters}}[$__range])) and on (issue) (${inRange})")
      (target "D" "" "sum by (${issueLabels}) (sum_over_time(${sum5m}{${filters}}[$__interval]))")
    ];
    transformations = [
      {
        id = "timeSeriesTable";
        options.D.stat = "sum";
      }
      {
        id = "merge";
        options = { };
      }
      {
        id = "organize";
        options = {
          excludeByName = {
            Time = true;
            deployment_environment = true;
            search = true;
          };
          indexByName = {
            message = 0;
            service = 1;
            operation = 2;
            error_type = 3;
            source = 4;
            "Value #A" = 5;
            "Trend #D" = 6;
            "Value #B" = 7;
            "Value #C" = 8;
            issue = 9;
          };
          renameByName = {
            message = "Message";
            service = "Service";
            operation = "Operation";
            error_type = "Type";
            source = "Source";
            "Value #A" = "Events";
            "Trend #D" = "Trend";
            "Value #B" = "First seen";
            "Value #C" = "Last seen";
            issue = "Issue";
          };
        };
      }
      {
        id = "sortBy";
        options.sort = [
          {
            field = "Events";
            desc = true;
          }
        ];
      }
    ];
    fieldConfig = {
      defaults.custom = {
        filterable = true;
        cellOptions.type = "auto";
      };
      overrides = [
        {
          matcher = {
            id = "byName";
            options = "Message";
          };
          properties = [
            {
              id = "links";
              value = [ issueLink ];
            }
            {
              id = "custom.minWidth";
              value = 280;
            }
          ];
        }
        {
          matcher = {
            id = "byName";
            options = "Trend";
          };
          properties = [
            {
              id = "custom.cellOptions";
              value = {
                type = "sparkline";
                drawStyle = "bars";
                fillOpacity = 60;
                lineWidth = 0;
                hideValue = true;
              };
            }
            {
              id = "custom.width";
              value = 140;
            }
          ];
        }
        {
          matcher = {
            id = "byRegexp";
            options = "First seen|Last seen";
          };
          properties = [
            {
              id = "unit";
              value = "dateTimeFromNow";
            }
            {
              id = "custom.width";
              value = 120;
            }
          ];
        }
      ]
      # The message takes what the others leave.
      ++
        lib.mapAttrsToList
          (name: width: {
            matcher = {
              id = "byName";
              options = name;
            };
            properties = [
              {
                id = "custom.width";
                value = width;
              }
            ];
          })
          {
            Service = 190;
            Operation = 210;
            Type = 130;
            Source = 80;
            Events = 80;
            Issue = 120;
          };
    };
    options = {
      showHeader = true;
      cellHeight = "sm";
      footer.show = false;
    };
  };

  # Logs whose line or error says what the issue's message does, up to its
  # first value.
  logs = {
    type = "logs";
    datasource = loki;
    title = "Logs of the selected issue";
    description = "The service's log lines whose message, or its `error` field, starts the way the issue's does (`search`, regex metacharacters as `.`). For an issue counted from spans these are the logs that report the same error, if any do.";
    targets = [
      {
        refId = "A";
        datasource = loki;
        expr = ''{service_name="''${issue_service:raw}", deployment_environment="$env"} | line_format "{{__line__}}: {{.error}}" |~ "(?i)''${issue_search:raw}"'';
        maxLines = 100;
      }
    ];
    options = {
      showTime = true;
      wrapLogMessage = true;
      sortOrder = "Descending";
      enableLogDetails = true;
    };
  };

  traces = {
    type = "table";
    datasource = tempo;
    title = "Traces of the selected issue";
    description = "Error spans of the service in the environment whose status message, or exception event's message, contains the issue's message up to its first value. Prod error traces are always kept; elsewhere traces are sampled.";
    targets = [
      {
        refId = "A";
        datasource = tempo;
        queryType = "traceql";
        query = ''{ resource.service.name = "''${issue_service:raw}" && (resource.deployment.environment = "$env" || resource.deployment.environment.name = "$env") && status = error && (statusMessage =~ "(?i).*''${issue_search:raw}.*" || event.exception.message =~ "(?i).*''${issue_search:raw}.*") }'';
        limit = 20;
        spss = 3;
        tableType = "traces";
      }
    ];
  };

  panel =
    x: y: w: h: p:
    p
    // {
      gridPos = {
        inherit
          x
          y
          w
          h
          ;
      };
    };
  row = y: title: {
    type = "row";
    inherit title;
    collapsed = false;
    gridPos = {
      x = 0;
      inherit y;
      w = 24;
      h = 1;
    };
    panels = [ ];
  };

  layout = [
    (row 0 "Overview")
    (panel 0 1 6 4 (
      stat "Events" "Error spans and error log records in the range." [
        (instant "A" "sum(sum_over_time(${sum5m}{${filters}}[$__range]))")
      ]
    ))
    (panel 6 1 6 4 (
      stat "Issues" "Issues with an event in the range." [
        (instant "A" "count(${inRange})")
      ]
    ))
    (panel 12 1 6 4 (
      stat "New issues" "Issues first seen in the range." [
        (instant "A" "count((${firstSeen}{${filters}} > time() - $__range_s) and on (issue) (${inRange}))")
      ]
    ))
    (panel 18 1 6 4 (
      stat "Services" "Services with an error in the range." [
        (instant "A" "count(count by (service) (${inRange}))")
      ]
    ))
    (panel 0 5 24 7 (
      bars "Events by service" "Per step." [
        (target "A" "{{service}}" "sum by (service) (sum_over_time(${sum5m}{${filters}}[$__interval]))")
      ]
    ))
    (row 12 "Issues")
    (panel 0 13 24 14 issues)
    (row 27 "Selected issue: $issue_message")
    (panel 0 28 24 6 (
      bars "Events of the selected issue" "Per step." [
        (target "A" "{{source}} {{operation}}"
          "sum by (source, operation) (sum_over_time(${sum5m}{${selected}}[$__interval]))"
        )
      ]
    ))
    (panel 0 34 12 12 logs)
    (panel 12 34 12 12 traces)
  ];

  variable = name: label: query: {
    inherit name label query;
    type = "query";
    datasource = prometheus;
    refresh = 2;
    sort = 1;
  };
  all = {
    includeAll = true;
    multi = true;
    allValue = ".*";
    current = {
      text = "All";
      value = "$__all";
    };
  };
  # What the selected issue's panels need of it.
  ofIssue =
    name: field:
    variable name "" "label_values(${sum5m}{${selected}}, ${field})"
    // {
      hide = 2;
    };

  dashboard = {
    inherit uid;
    title = "Error tracking";
    schemaVersion = 39;
    version = 1;
    editable = false;
    tags = [
      "macro"
      "errors"
    ];
    timezone = "browser";
    refresh = "1m";
    time = {
      from = "now-24h";
      to = "now";
    };
    description = "Backend errors grouped into issues, from every error span and error log record before sampling. Definitions: infra/k8s/observability/cluster/modules/derived-metrics/errors.nix.";
    templating.list = [
      (
        variable "env" "Environment" "label_values(${sum5m}, deployment_environment)"
        // {
          current = {
            text = "dev";
            value = "dev";
          };
        }
      )
      (
        variable "service" "Service" ''label_values(${sum5m}{deployment_environment="$env"}, service)''
        // all
      )
      (
        variable "source" "Source" ''label_values(${sum5m}{deployment_environment="$env"}, source)'' // all
      )
      {
        name = "text";
        label = "Message contains";
        type = "textbox";
        query = "";
      }
      {
        name = "issue";
        label = "Issue";
        type = "textbox";
        query = "";
      }
      (ofIssue "issue_service" "service")
      (ofIssue "issue_search" "search")
      (ofIssue "issue_message" "message")
    ];
    panels = lib.imap1 (id: p: p // { inherit id; }) layout;
  };

  # ---- Alert rules ----

  expression = refId: model: {
    inherit refId;
    datasourceUid = "__expr__";
    relativeTimeRange = {
      from = 0;
      to = 0;
    };
    model = model // {
      inherit refId;
    };
  };

  # The rules are in shadow: they notify GoAlert's `Notify` service and never
  # page (alerting.nix routes `shadow`); dev's notify no one.
  rule =
    {
      env,
      kind,
      title,
      summary,
      description,
      expr,
      issue ? true,
    }:
    {
      uid = "errors-${kind}-${env}";
      title = "[SHADOW] ${title} (${env})";
      condition = "C";
      for = "0s";
      noDataState = "OK";
      execErrState = "KeepLast";
      isPaused = false;
      labels = {
        shadow = "datadog";
        datadog_monitor = "error-tracking-${kind}";
        datadog_route = if env == "prod" then "notify" else "silent";
        severity = "warning";
        environment = env;
      };
      annotations = {
        inherit summary;
        description =
          description
          + lib.optionalString issue " Issue {{ $labels.issue }}: ${uid} dashboard, `var-issue={{ $labels.issue }}`."
          + " Shadow of Datadog Error Tracking's alerts: it notifies, never pages.";
        __dashboardUid__ = uid;
        __panelId__ = "8";
      };
      data = [
        {
          refId = "A";
          datasourceUid = "prometheus";
          relativeTimeRange = {
            from = 900;
            to = 0;
          };
          model = {
            refId = "A";
            inherit expr;
            instant = true;
            range = false;
            intervalMs = 1000;
            maxDataPoints = 43200;
          };
        }
        (expression "B" {
          type = "reduce";
          expression = "A";
          reducer = "last";
        })
        (expression "C" {
          type = "math";
          expression = "is_number($B) && $B > 0";
        })
      ];
    };

  rules =
    env:
    let
      f = ''deployment_environment="${env}"'';
    in
    [
      (rule {
        inherit env;
        kind = "new";
        title = "New error issue";
        summary = "New error in {{ $labels.service }}, issue {{ $labels.issue }}";
        description = "First tracked in the last 15 minutes, and not seen in the 30 days before. Quiet for a service's first day of spans, when every issue it has is new (a service with no spans only waits for the tracker's own first day).";
        expr = noText "(last_over_time(${firstSeen}{${f}}[10m]) > time() - 900) and on () (time() - min(last_over_time(${started}[10m])) > 86400) unless on (deployment_environment, service) (time() - last_over_time(${serviceStarted}{${f}}[10m]) <= 86400)";
      })
      (rule {
        inherit env;
        kind = "spike";
        title = "Error issue spiking";
        summary = "{{ $labels.service }}: {{ $values.B.Value }} errors in 15 minutes, issue {{ $labels.issue }}";
        description = "At least 50 events in the last 15 minutes and four times its rate of the day before (none counts as zero), for an issue older than a day.";
        expr =
          let
            recent = "sum_over_time(${sum5m}{${f}}[15m])";
          in
          noText "(${recent} >= 50) > 4 * (sum_over_time(${sum5m}{${f}}[1d] offset 15m) / 96 or ${recent} * 0) and (last_over_time(${firstSeen}{${f}}[10m]) < time() - 86400)";
      })
    ];
  # An alert's labels reach GoAlert: the issue id and its dashboard link stand
  # in for the free text, so only these labels go out.
  noText = expr: "max by (deployment_environment, service, issue) (${expr})";

  # Messages the normalisation misses (an id it doesn't know) make an issue
  # per event. The raw metric stops at Mimir's per-metric cap (50k) and the
  # recording rules remember at most 4000 prod issues and 1000 others
  # (derived-metrics/errors.nix); this says so at a fifth of the one and 90%
  # of the others, counting series written in the last hour, not only now.
  series = rule {
    env = "prod";
    kind = "series";
    issue = false;
    title = "Error tracking near its series bounds";
    summary = "Error tracking near its series bounds: messages may carry an id the normalisation misses";
    description = "`macro_error_tracking_events` had more than 10000 series in the last hour, or the remembered issues passed 90% (3600 prod, 900 other environments); once full, new issues wait for room. The busiest issues on the dashboard show which messages need a rule in derived-metrics/errors.nix.";
    expr = "(count(last_over_time(macro_error_tracking_events[1h])) > 10000) or (count(${lastSeen}{deployment_environment=\"prod\"}) > 3600) or (count(${lastSeen}{deployment_environment!=\"prod\"}) > 900)";
  };
in
{
  inherit dashboard;

  group = {
    orgId = 1;
    name = "Error tracking";
    folder = "Datadog shadow";
    interval = "1m";
    rules = rules "prod" ++ rules "dev" ++ [ series ];
  };
}
