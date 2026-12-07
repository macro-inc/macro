# Builders the ported Datadog dashboards share: query targets for each
# datasource, panels, links onward to the traces and logs behind a panel, and
# the row layout. A dashboard file describes its rows and panels with these;
# `default.nix` turns each into Grafana's dashboard JSON and `mapping.nix`
# into its section of MAPPING.md.
#
# A panel is an attribute set:
# - `title`, `description`, `unit`, `targets` (from the target builders);
# - `kind`: "series" (default), "bars", "stat", "table", "logs", "traces",
#   "ranked" (horizontal bars, largest first) or "alerts" (the alert rules
#   whose labels match `filter`);
# - `thresholds`: { critical; warning?; below? } the monitor's bands, drawn
#   as lines with the bad side shaded;
# - `reference`: { value; label; } a dashed line Datadog drew as a marker
#   (a limit to read against, no monitor behind it);
# - `links`: panel links (`traces`, `logs`) shown in the panel header;
#   `dataLinks`: the same on each series, where `${__field.labels.<name>}`
#   is that series' label;
# - `timeFrom`: a fixed window ("2h"), for TraceQL metrics, which Tempo
#   answers for at most 3 hours;
# - `interval`: the panel's minimum step; `legend = "table"`; `min`;
#   `overrides`; `noValue`;
# - `w`, `h`: grid width and height (default 8 by 8);
# - `datadog`: Datadog's panel title, when it differs from `title`;
# - `status`: what MAPPING.md says about it: `data` ("prod", "dev", "local"
#   or "none": where it shows data today), `fidelity` ("same", "approx", or
#   "new" for a panel Datadog's dashboard doesn't have), and `note`.
# - `extra`: raw Grafana panel JSON merged last.
{ lib }:
rec {
  ds = {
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
    cloudwatch = {
      type = "cloudwatch";
      uid = "cloudwatch";
    };
    mixed = {
      type = "datasource";
      uid = "-- Mixed --";
    };
  };

  signalName = {
    prometheus = "Mimir";
    loki = "Loki";
    tempo = "Tempo";
    cloudwatch = "CloudWatch";
  };

  # ---------------------------------------------------------------- targets

  # PromQL over Mimir. `exemplars` shows the trace exemplars Mimir holds for
  # the series (span metrics): a dot on the graph that opens the trace.
  prom = legendFormat: expr: {
    datasource = ds.prometheus;
    inherit expr legendFormat;
    range = true;
  };
  promInstant =
    legendFormat: expr:
    prom legendFormat expr
    // {
      instant = true;
      range = false;
      format = "table";
    };
  withExemplars = target: target // { exemplar = true; };

  # LogQL metric queries and log streams.
  loki = legendFormat: expr: {
    datasource = ds.loki;
    inherit expr legendFormat;
    queryType = "range";
  };
  lokiStream = expr: {
    datasource = ds.loki;
    inherit expr;
    queryType = "range";
  };

  # TraceQL: a metrics query (`| rate()`, `| quantile_over_time(...)`) as
  # series, or a search as a table of traces.
  traceqlMetrics = query: {
    datasource = ds.tempo;
    queryType = "traceql";
    inherit query;
    metricsQueryType = "range";
    limit = 20;
    tableType = "traces";
  };
  traceqlSearch = query: {
    datasource = ds.tempo;
    queryType = "traceql";
    inherit query;
    limit = 20;
    spss = 3;
    tableType = "traces";
  };

  # CloudWatch in us-east-1. A dimension value "*" matches every value (and
  # turns off exact matching). `period` is CloudWatch's, in seconds, or ""
  # for Grafana's choice by range. Metric math can't name another query
  # (Grafana sends each on its own, so CloudWatch answers "ID not found"):
  # nest SEARCH inside one expression, or join queries with `math`, naming
  # them by `refId` and hiding the inputs.
  cloudwatch =
    {
      namespace,
      metric,
      dimensions,
      statistic,
      period ? "",
      label ? "",
      refId ? null,
      hide ? false,
    }:
    {
      datasource = ds.cloudwatch;
      region = "us-east-1";
      inherit
        namespace
        dimensions
        statistic
        period
        label
        ;
      metricName = metric;
      matchExact = !(lib.any (values: lib.elem "*" (lib.toList values)) (lib.attrValues dimensions));
      metricQueryType = 0;
      metricEditorMode = 0;
      queryMode = "Metrics";
    }
    // lib.optionalAttrs (refId != null) { inherit refId; }
    // lib.optionalAttrs hide { hide = true; };
  # Metric math: SEARCH(...) and the functions over it, in one expression.
  # Grafana refuses a query without a statistic, even when it reads none.
  cloudwatchMath =
    {
      expression,
      label ? "",
      period ? "",
      refId ? null,
      hide ? false,
    }:
    {
      datasource = ds.cloudwatch;
      region = "us-east-1";
      inherit
        expression
        label
        period
        ;
      statistic = "Average";
      metricQueryType = 0;
      metricEditorMode = 1;
      queryMode = "Metrics";
    }
    // lib.optionalAttrs (refId != null) { inherit refId; }
    // lib.optionalAttrs hide { hide = true; };

  # A Grafana server-side expression over other queries by refId (`$A`):
  # series join on their labels.
  math = refId: expression: {
    datasource = {
      type = "__expr__";
      uid = "__expr__";
    };
    type = "math";
    inherit refId expression;
  };

  # The query text as MAPPING.md prints it.
  targetText =
    target:
    let
      type = target.datasource.type;
    in
    if type == "prometheus" then
      target.expr
    else if type == "loki" then
      target.expr
    else if type == "tempo" then
      target.query
    else if type == "__expr__" then
      "Grafana math: ${target.expression}"
    else if target ? expression then
      target.expression
    else
      "${target.namespace} ${target.metricName} {${
        lib.concatStringsSep ", " (
          lib.mapAttrsToList (
            name: values: "${name}=${lib.concatStringsSep "|" (lib.toList values)}"
          ) target.dimensions
        )
      }} ${target.statistic}${lib.optionalString (target.period != "") " per ${target.period}s"}";

  # ------------------------------------------------------------------ links

  # Percent-encode what would break a URL's query string; `$` and braces stay,
  # so Grafana interpolates `${__from}`, `$env` and `${__field.labels.x}`
  # before it opens the link.
  urlEncode =
    builtins.replaceStrings
      [
        "%"
        " "
        "\""
        "#"
        "&"
        "+"
        "\\"
        "|"
        "<"
        ">"
        "'"
        "\n"
        "="
        "["
        "]"
        "^"
        "`"
      ]
      [
        "%25"
        "%20"
        "%22"
        "%23"
        "%26"
        "%2B"
        "%5C"
        "%7C"
        "%3C"
        "%3E"
        "%27"
        "%0A"
        "%3D"
        "%5B"
        "%5D"
        "%5E"
        "%60"
      ];

  # An Explore pane on a datasource, over the dashboard's time range.
  explore =
    datasource: query:
    "/explore?schemaVersion=1&orgId=1&panes="
    + urlEncode (
      builtins.toJSON {
        x = {
          datasource = datasource.uid;
          queries = [ ({ refId = "A"; } // query) ];
          range = {
            from = "\${__from}";
            to = "\${__to}";
          };
        };
      }
    );

  # Links onward: the traces or log lines behind a panel, in Explore.
  traces = title: query: {
    inherit title;
    url = explore ds.tempo {
      datasource = ds.tempo;
      queryType = "traceql";
      inherit query;
      limit = 50;
      tableType = "traces";
    };
    targetBlank = false;
  };
  logs = title: expr: {
    inherit title;
    url = explore ds.loki {
      datasource = ds.loki;
      inherit expr;
      queryType = "range";
    };
    targetBlank = false;
  };
  # Another dashboard, keeping the time range and variables.
  dashboard = title: uid: {
    inherit title;
    url = "/d/${uid}?\${__url_time_range}&\${__all_variables}";
    targetBlank = false;
  };

  # ------------------------------------------------------------- thresholds

  thresholdSteps =
    {
      critical,
      warning ? null,
      below ? false,
    }:
    if below then
      [
        {
          color = "red";
          value = null;
        }
      ]
      ++ (
        if warning == null then
          [
            {
              color = "transparent";
              value = critical;
            }
          ]
        else
          [
            {
              color = "orange";
              value = critical;
            }
            {
              color = "transparent";
              value = warning;
            }
          ]
      )
    else
      [
        {
          color = "transparent";
          value = null;
        }
      ]
      ++ lib.optional (warning != null) {
        color = "orange";
        value = warning;
      }
      ++ [
        {
          color = "red";
          value = critical;
        }
      ];

  thresholdText =
    t:
    let
      side = if t.below or false then "below" else "above";
      fmt = v: builtins.toJSON v;
    in
    "critical ${side} ${fmt t.critical}${
      lib.optionalString (t ? warning && t.warning != null) ", warning ${side} ${fmt t.warning}"
    }";

  # ----------------------------------------------------------------- panels

  refIds = lib.stringToCharacters "ABCDEFGHIJKLMNOPQRSTUVWXYZ";

  panelDatasource =
    targets:
    let
      uids = lib.unique (
        map (target: target.datasource.uid) (
          lib.filter (target: target.datasource.uid != "__expr__") targets
        )
      );
    in
    if builtins.length uids == 1 then
      (lib.findFirst (target: target.datasource.uid == builtins.head uids) null targets).datasource
    else
      ds.mixed;

  # Grafana panel JSON for a panel spec (without id and gridPos).
  render =
    spec:
    let
      kind = spec.kind or "series";
      numbered = lib.imap0 (
        i: target: { refId = target.refId or (builtins.elemAt refIds i); } // target
      ) (spec.targets or [ ]);
      # A ranked panel draws a bar per series: an instant query's table
      # would reduce to its last row.
      targets =
        if kind == "ranked" then
          map (target: target // lib.optionalAttrs (target ? format) { format = "time_series"; }) numbered
        else
          numbered;
      unit = spec.unit or "short";
      graph = {
        type = "timeseries";
        fieldConfig = {
          defaults = {
            inherit unit;
            links = spec.dataLinks or [ ];
            custom = {
              lineWidth = if kind == "bars" then 0 else 2;
              fillOpacity = if kind == "bars" then 80 else 0;
              drawStyle = if kind == "bars" then "bars" else "line";
              showPoints = "auto";
              # Nothing happened is a gap, not zero.
              spanNulls = false;
              # Stacked, except against a band: a monitor judges each
              # series alone, so a stack would cross it falsely.
              stacking.mode = if kind == "bars" && !(spec ? thresholds) then "normal" else "none";
            }
            // lib.optionalAttrs (spec ? thresholds) (
              {
                thresholdsStyle.mode = "line+area";
              }
              # Keep the band in view when the series sits far from it:
              # the axis reaches past an upper band, and down to zero for a
              # lower one.
              // (
                if spec.thresholds.below or false then
                  lib.optionalAttrs (spec.thresholds.critical >= 0) { axisSoftMin = 0; }
                else
                  {
                    axisSoftMax = if spec.thresholds.critical > 0 then spec.thresholds.critical * 1.2 else 1;
                  }
              )
            )
            // lib.optionalAttrs (spec ? reference) {
              thresholdsStyle.mode = "dashed";
              # From zero to past the line, so a series far above or
              # below it never zooms the line out of view.
              axisSoftMin = 0;
              axisSoftMax = spec.reference.value * 1.1;
            };
          }
          // lib.optionalAttrs (spec ? reference) {
            thresholds = {
              mode = "absolute";
              steps = [
                {
                  color = "transparent";
                  value = null;
                }
                {
                  color = "orange";
                  value = spec.reference.value;
                }
              ];
            };
          }
          # Bars are counts and sums: from zero, so their heights compare.
          // lib.optionalAttrs (spec ? min || kind == "bars") { min = spec.min or 0; }
          // lib.optionalAttrs (spec ? thresholds) {
            thresholds = {
              mode = "absolute";
              steps = thresholdSteps spec.thresholds;
            };
            color.mode = "palette-classic";
          };
          overrides = spec.overrides or [ ];
        };
        options = {
          tooltip = {
            mode = "multi";
            sort = "desc";
          };
          legend = {
            displayMode = spec.legend or "list";
            placement = "bottom";
            showLegend = true;
          }
          // lib.optionalAttrs ((spec.legend or "list") == "table") {
            calcs = [
              "max"
              "lastNotNull"
            ];
            sortBy = "Max";
            sortDesc = true;
          };
        };
      };
      byKind = {
        series = graph;
        bars = graph;
        stat = {
          type = "stat";
          fieldConfig = {
            defaults = {
              inherit unit;
              noValue = spec.noValue or "No data";
              links = spec.dataLinks or [ ];
              color = {
                mode = "fixed";
                fixedColor = "text";
              };
            }
            // lib.optionalAttrs (spec ? thresholds) {
              thresholds = {
                mode = "absolute";
                steps = thresholdSteps spec.thresholds;
              };
              color.mode = "thresholds";
            };
            overrides = [ ];
          };
          options = {
            colorMode = "value";
            graphMode = "area";
            reduceOptions.calcs = [ "lastNotNull" ];
          };
        };
        table = {
          type = "table";
          fieldConfig = {
            defaults = {
              inherit unit;
              links = spec.dataLinks or [ ];
            };
            overrides = spec.overrides or [ ];
          };
          options.showHeader = true;
        };
        logs = {
          type = "logs";
          options = {
            showTime = true;
            wrapLogMessage = true;
            sortOrder = "Descending";
            enableLogDetails = true;
            dedupStrategy = "none";
          };
        };
        traces = {
          type = "table";
          options.showHeader = true;
        };
        # Instant values as horizontal bars, worst first (the query sorts).
        ranked = {
          type = "bargauge";
          fieldConfig = {
            defaults = {
              inherit unit;
              links = spec.dataLinks or [ ];
              min = 0;
              color.mode = "continuous-GrYlRd";
            };
            overrides = [ ];
          };
          options = {
            orientation = "horizontal";
            displayMode = "basic";
            valueMode = "color";
            namePlacement = "left";
            showUnfilled = true;
            # Fixed bar heights, so two bars don't fill the panel.
            sizing = "manual";
            minVizHeight = 16;
            maxVizHeight = 24;
            reduceOptions = {
              calcs = [ "lastNotNull" ];
              values = false;
            };
          };
        };
        alerts = {
          type = "alertlist";
          options = {
            viewMode = "list";
            groupMode = "default";
            groupBy = [ ];
            maxItems = 50;
            # Importance: firing first.
            sortOrder = 3;
            dashboardAlerts = false;
            alertName = "";
            alertInstanceLabelFilter = spec.filter;
            datasource = "grafana";
            stateFilter = {
              firing = true;
              pending = true;
              recovering = true;
              noData = true;
              normal = true;
              error = true;
            };
            showInstances = true;
          };
        };
      };
    in
    lib.recursiveUpdate (
      byKind.${kind}
      // {
        inherit (spec) title;
        # Grafana ignores a panel's own window under an absolute dashboard
        # range; say so where the window matters.
        description =
          (spec.description or "")
          + lib.optionalString (spec ? timeFrom) (
            (lib.optionalString (spec ? description) " ")
            + "Its window is fixed (${spec.timeFrom}) only while the dashboard's range is relative; under an absolute range it shows that range${
              lib.optionalString (lib.any (
                target: target ? metricsQueryType
              ) targets) ", and Tempo refuses one over 3 hours"
            }."
          );
      }
      // lib.optionalAttrs (targets != [ ]) {
        datasource = panelDatasource targets;
        inherit targets;
      }
      // {
        links = spec.links or [ ];
      }
      // lib.optionalAttrs (spec ? timeFrom) {
        inherit (spec) timeFrom;
        hideTimeOverride = false;
      }
      // lib.optionalAttrs (spec ? interval) { inherit (spec) interval; }
      # TraceQL metrics name a series by its whole label set
      # (`{p=0.95, span.search.caller="x"}`); keep the grouping value.
      // lib.optionalAttrs (lib.any (target: target ? metricsQueryType) targets) {
        transformations = [
          {
            id = "renameByRegex";
            options = {
              regex = ''^\{.*="([^"]*)".*\}$'';
              renamePattern = "$1";
            };
          }
        ];
      }
    ) (spec.extra or { });

  # ---------------------------------------------------------------- layout

  # Rows top to bottom; within a row panels flow left to right, wrapping at
  # 24 columns. Returns the panels with ids and grid positions.
  layout =
    rows:
    let
      placeRow =
        acc: row:
        let
          header = {
            type = "row";
            inherit (row) title;
            collapsed = false;
            panels = [ ];
            gridPos = {
              x = 0;
              inherit (acc) y;
              w = 24;
              h = 1;
            };
          };
          flowed =
            lib.foldl'
              (
                state: spec:
                let
                  w = spec.w or 8;
                  h = spec.h or 8;
                  wrap = state.x + w > 24;
                  x = if wrap then 0 else state.x;
                  y = if wrap then state.y + state.lineHeight else state.y;
                  lineHeight = if wrap then h else lib.max state.lineHeight h;
                in
                {
                  x = x + w;
                  inherit y lineHeight;
                  panels = state.panels ++ [
                    (
                      render spec
                      // {
                        gridPos = {
                          inherit
                            x
                            y
                            w
                            h
                            ;
                        };
                      }
                    )
                  ];
                }
              )
              {
                x = 0;
                y = acc.y + 1;
                lineHeight = 0;
                panels = [ ];
              }
              row.panels;
        in
        {
          y = flowed.y + flowed.lineHeight;
          panels = acc.panels ++ [ header ] ++ flowed.panels;
        };
      placed = lib.foldl' placeRow {
        y = 0;
        panels = [ ];
      } rows;
    in
    lib.imap1 (id: panel: panel // { inherit id; }) placed.panels;

  # -------------------------------------------------------------- variables

  # The environment, from a metric's `deployment_environment` values: prod
  # once prod sends it, else dev's. The regex keeps local, CI and the web
  # app's `development` out (`webEnvVariable` takes that one instead).
  webEnvVariable = metric: envVariable metric // { regex = "/^(prod|development)$/"; };
  envVariable = metric: {
    name = "env";
    label = "Environment";
    type = "query";
    datasource = ds.prometheus;
    query = {
      query = "label_values(${metric}, deployment_environment)";
      refId = "env";
    };
    regex = "/^(prod|dev)$/";
    refresh = 2;
    # Reverse alphabetical: prod, then dev.
    sort = 2;
    includeAll = false;
    multi = false;
  };
  lokiEnvVariable = selector: {
    name = "env";
    label = "Environment";
    type = "query";
    datasource = ds.loki;
    query = {
      label = "deployment_environment";
      stream = selector;
      type = 1;
      refId = "env";
    };
    regex = "/^(prod|dev)$/";
    refresh = 2;
    sort = 2;
    includeAll = false;
    multi = false;
  };
  # Every value of a label, `.*` when all are chosen.
  labelVariable = name: label: metric: labelName: {
    inherit name label;
    type = "query";
    datasource = ds.prometheus;
    query = {
      query = "label_values(${metric}, ${labelName})";
      refId = name;
    };
    refresh = 2;
    sort = 1;
    includeAll = true;
    allValue = ".*";
    multi = true;
    current = {
      text = "All";
      value = "$__all";
    };
  };
  customVariable = name: label: values: {
    inherit name label;
    type = "custom";
    query = lib.concatStringsSep "," values;
    current = {
      text = builtins.head values;
      value = builtins.head values;
    };
    options = [ ];
  };

  # ---------------------------------------------------- Grafana's own rules

  # prod-alerts.nix entries by uid.
  prodAlerts = builtins.listToAttrs (
    map (entry: {
      name = entry.uid;
      value = entry;
    }) (lib.concatMap (row: row.alerts) (import ../prod-alerts.nix).rows)
  );

  # A panel from a prod-alerts.nix entry: its CloudWatch query and bands, so
  # the rule that pages and the graph beside it read one definition.
  prodAlert =
    entry: extra:
    {
      inherit (entry) title unit;
      description = "${
        if entry ? recover then
          "Grafana's rule `${entry.uid}` reads this query (prod-alerts.nix): it fires when the ${entry.reducer} over ${toString (entry.window / 60)} minutes reaches the band and resolves when the ${entry.recoverReducer} is back past ${builtins.toJSON entry.recover}."
        else
          "Grafana's paging rule `${entry.uid}` reads this query (prod-alerts.nix): it fires when the ${entry.reducer} over ${toString (entry.window / 60)} minutes is ${entry.firesWhen} the band."
      } ${lib.optionalString (entry ? runbook) "Runbook: docs/runbooks/${entry.runbook}."}";
      targets = [
        (cloudwatch {
          inherit (entry.metric) namespace dimensions statistic;
          metric = entry.metric.metricName;
          period = "60";
        })
      ];
      thresholds = {
        inherit (entry) critical;
        below = entry.firesWhen == "below";
      }
      // lib.optionalAttrs (entry ? warning) { inherit (entry) warning; };
      links = [
        {
          title = "Rule ${entry.uid}";
          url = "/alerting/grafana/${entry.uid}-crit/view";
          targetBlank = false;
        }
      ]
      ++ lib.optional (entry ? runbook) {
        title = "Runbook";
        url = "https://github.com/macro-inc/macro/blob/main/docs/runbooks/${entry.runbook}";
        targetBlank = true;
      };
      status = {
        data = "prod";
        fidelity = "same";
        note =
          if entry ? recover then
            "Same CloudWatch metric and band as the Datadog monitor, which also recovers past ${builtins.toJSON entry.recover}; Grafana's rule `${entry.uid}` ${
              if entry.pages or false then "pages" else "notifies"
            } on it."
          else
            "Same CloudWatch metric and band as the Datadog monitor; Grafana's rule `${entry.uid}` pages on it.";
      };
    }
    // extra;

  # The alert rules behind a dashboard, with their state: Grafana's paging
  # rules and the Datadog shadows, picked by label (`{service="x"}`).
  # A row of its own, last.
  alertRules = filter: {
    title = "Alert rules";
    panels = [
      {
        title = "Rules for these signals, and their state";
        kind = "alerts";
        description = "Grafana's alert rules on this dashboard's signals: the paging rules and the Datadog monitors' shadows (`shadow=datadog`).";
        inherit filter;
        w = 24;
        h = 6;
        status = {
          data = "prod";
          fidelity = "new";
          note = "Grafana's rule list, by label `${filter}`.";
        };
      }
    ];
  };

  # -------------------------------------------------------- PromQL helpers

  # How unusual each series is now: standard deviations from its own last
  # day, at 5-minute resolution. Stands in for Datadog's `anomalies(x,
  # 'agile', 3)`, whose band is the same idea with seasonality; 3 is its
  # bound.
  zScore =
    expr: "((${expr}) - avg_over_time((${expr})[1d:5m])) / (stddev_over_time((${expr})[1d:5m]) > 0)";

  # Span metrics (sampler's spanmetrics connector, every span before
  # sampling): cumulative counters, one series per sampler replica.
  # Latency is a native histogram; the classic `_bucket` series it replaced
  # answers only for ranges before the switch.
  spanCalls =
    window: by: selector:
    "sum by (${by}) (increase(traces_spanmetrics_calls_total{${selector}}[${window}]))";
  spanQuantile =
    q: window: by: selector:
    "histogram_quantile(${q}, sum by (${by}) (rate(traces_spanmetrics_latency{${selector}}[${window}]))) or histogram_quantile(${q}, sum by (le, ${by}) (rate(traces_spanmetrics_latency_bucket{${selector}}[${window}])))";

  # Derived distributions are native histograms of delta samples.
  # Rounded to a thousandth: a bucket of zero readings reads as 1e-128.
  deltaQuantile =
    q: window: by: metric: selector:
    "round(histogram_quantile(${q}, sum by (${by}) (sum_over_time(${metric}{${selector}}[${window}]))), 0.001)";
  deltaCount =
    window: by: metric: selector:
    "histogram_count(sum by (${by}) (sum_over_time(${metric}{${selector}}[${window}])))";
  deltaHistSum =
    window: by: metric: selector:
    "histogram_sum(sum by (${by}) (sum_over_time(${metric}{${selector}}[${window}])))";
  # A gauge-like distribution (one reading per span or log line): its
  # largest reading in a window is the top of the native histogram.
  # Rounded to a thousandth: a zero reading's bucket reads as 1e-128.
  deltaMax =
    window: by: metric: selector:
    "round(histogram_quantile(1, sum by (${by}) (sum_over_time(${metric}{${selector}}[${window}]))), 0.001)";
  deltaMin =
    window: by: metric: selector:
    "round(histogram_quantile(0, sum by (${by}) (sum_over_time(${metric}{${selector}}[${window}]))), 0.001)";

  # Derived metrics (modules/derived-metrics) are delta samples: a window is a
  # `sum_over_time`, never a `rate`.
  deltaSum =
    window: by: metric: selector:
    "sum by (${by}) (sum_over_time(${metric}{${selector}}[${window}]))";
  # Cumulative OpenTelemetry counters from services (`_total`).
  increaseSum =
    window: by: metric: selector:
    "sum by (${by}) (increase(${metric}{${selector}}[${window}]))";
}
