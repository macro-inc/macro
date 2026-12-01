# Builders for the AWS dashboards: CloudWatch SEARCH queries, panels laid out
# in rows, and the `env` and `filter` variables every AWS dashboard shares.
#
# Every panel is one or more SEARCH expressions rather than a list of named
# resources, so a new service, queue, function or table shows up without an
# edit. The `env` variable is a SEARCH term (`prod` or `dev`, matched against
# every dimension value) and `filter` is free text the viewer types to narrow
# every panel at once.
#
# Cost: CloudWatch bills GetMetricData per metric a SEARCH returns, on every
# load and refresh. So detail rows start collapsed (Grafana queries a
# collapsed row only when it is opened), dashboards don't auto-refresh unless
# asked, and the refresh picker stops at 5m.
{ lib }:
let
  datasource = {
    type = "cloudwatch";
    uid = "cloudwatch";
  };

  # SEARCH terms per environment, matched against every dimension value.
  # Prod resources from before the -prod suffix (the email tool's cluster,
  # queues, table and load balancers) are named in full; NOT dev keeps their
  # -dev twins out.
  envTerms = {
    prod = "((prod OR macro-email-tool OR macro-compare-service OR macro-convert-service) NOT dev)";
    dev = "dev";
  };

  # Panel ids: a row's panels count from its index times 100, so adding a
  # panel never renumbers another row's (links name panel ids).
  layout =
    rows:
    let
      place =
        state: panel:
        let
          w = panel.gridPos.w;
          h = panel.gridPos.h;
          wraps = state.x + w > 24;
          x = if wraps then 0 else state.x;
          y = if wraps then state.y + state.rowH else state.y;
          rowH = if wraps then h else lib.max state.rowH h;
        in
        {
          x = x + w;
          inherit y rowH;
          panels = state.panels ++ [
            (
              panel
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
        };
      placeRow =
        acc: indexed:
        let
          row = indexed.row;
          base = (indexed.index + 1) * 100;
          numbered = lib.imap1 (i: p: p // { id = base + i; }) row.panels;
          placed = lib.foldl' place {
            x = 0;
            y = acc.y + 1;
            rowH = 0;
            panels = [ ];
          } numbered;
          bodyHeight = placed.y + placed.rowH - (acc.y + 1);
          header = {
            id = base;
            type = "row";
            title = row.title;
            collapsed = row.collapsed or false;
            gridPos = {
              x = 0;
              y = acc.y;
              w = 24;
              h = 1;
            };
          };
          # A collapsed row carries its panels; an open one is followed by them.
          # Collapsed panels keep their y below the header so they open in place.
        in
        {
          y = acc.y + 1 + (if row.collapsed or false then 0 else bodyHeight);
          panels =
            acc.panels
            ++ (
              if row.collapsed or false then
                [ (header // { panels = placed.panels; }) ]
              else
                [ (header // { panels = [ ]; }) ] ++ placed.panels
            );
        };
    in
    (lib.foldl' placeRow {
      y = 0;
      panels = [ ];
    } (lib.imap0 (index: row: { inherit index row; }) rows)).panels;
in
rec {
  inherit datasource envTerms;

  # `${PROP('Dim.X')}` labels: CloudWatch names each series by that dimension.
  dim = name: "\${PROP('Dim.${name}')}";

  # One SEARCH: every metric named `metric` in `schema` ("AWS/SQS,QueueName")
  # whose dimensions match the dashboard's env and filter and `terms`.
  # `env = false` for resources that carry no environment in their names, or
  # the term of a dashboard's own `idEnvVariable` for opaque ids.
  search =
    {
      schema,
      metric,
      stat,
      label,
      terms ? "",
      # true for the shared `$env` selector, false for none, or a string: the
      # term of a dashboard's own selector (`idEnvVariable`).
      env ? true,
      period ? null,
      # "second" or "minute": divide a Sum by the period, for a rate that
      # doesn't change with the zoom.
      per ? null,
      refId ? "A",
      # A CloudWatch metric math id, for another query of the panel to name.
      id ? "",
      hide ? false,
    }:
    let
      all = lib.concatStringsSep " " (
        lib.filter (t: t != "") [
          "MetricName=\"${metric}\""
          (
            if builtins.isString env then
              env
            else if env then
              "$env"
            else
              ""
          )
          # In its own group, so an OR typed into it can't escape the
          # environment; the metric name keeps the group from being empty.
          "(MetricName=\"${metric}\" $filter)"
          terms
        ]
      );
      periodArg = if period == null then "$__period_auto" else toString period;
      base = "REMOVE_EMPTY(SEARCH('{${schema}} ${all}', '${stat}', ${periodArg}))";
    in
    {
      inherit
        refId
        datasource
        hide
        label
        ;
      region = "us-east-1";
      queryMode = "Metrics";
      metricQueryType = 0;
      metricEditorMode = 1;
      expression =
        if per == null then
          base
        else if per == "second" then
          "${base} / ${periodArg}"
        else if per == "minute" then
          "${base} / (${periodArg} / 60)"
        else
          throw "per: second or minute";
      # Unused by an expression, but Grafana refuses a query without one.
      statistic = stat;
      period = if period == null then "" else toString period;
      inherit id;
    };

  # A time series panel. `targets` is a list of `search` results; give each a
  # distinct refId. `w` is the width out of 24.
  timeseries =
    {
      title,
      description,
      targets,
      unit ? "short",
      w ? 8,
      h ? 9,
      min ? null,
      max ? null,
      thresholds ? null,
      stack ? false,
      bars ? false,
      transformations ? [ ],
      overrides ? [ ],
      legendCalcs ? [
        "max"
        "lastNotNull"
      ],
      # A legend column to sort by, largest first: "Max", "Mean", "Last *".
      legendSort ? "Max",
      # A fixed range for this panel ("30d"), for metrics published daily.
      timeFrom ? null,
      links ? [ ],
    }:
    {
      type = "timeseries";
      inherit
        links
        title
        description
        datasource
        targets
        transformations
        ;
      gridPos = {
        inherit w h;
        x = 0;
        y = 0;
      };
      fieldConfig = {
        defaults = {
          inherit unit;
          custom = {
            drawStyle = if bars then "bars" else "line";
            lineWidth = 1;
            fillOpacity = if stack || bars then 60 else 0;
            showPoints = "never";
            # CloudWatch returns only the periods that have data.
            spanNulls = true;
            stacking = {
              mode = if stack then "normal" else "none";
              group = "A";
            };
          }
          // lib.optionalAttrs (thresholds != null) { thresholdsStyle.mode = "dashed"; };
        }
        // lib.optionalAttrs (min != null) { inherit min; }
        // lib.optionalAttrs (max != null) { inherit max; }
        // lib.optionalAttrs (thresholds != null) {
          thresholds = {
            mode = "absolute";
            steps = [
              {
                color = "green";
                value = null;
              }
            ]
            ++ thresholds;
          };
        };
        inherit overrides;
      };
      options = {
        legend = {
          showLegend = true;
          displayMode = "table";
          placement = "bottom";
          calcs = legendCalcs;
          sortBy = legendSort;
          sortDesc = true;
        };
        tooltip = {
          mode = "multi";
          sort = "desc";
        };
      };
    }
    // lib.optionalAttrs (timeFrom != null) { inherit timeFrom; };

  # A time series panel of one SEARCH, one series per resource.
  panel =
    {
      title,
      description,
      schema,
      metric,
      stat,
      label,
      terms ? "",
      # true for the shared `$env` selector, false for none, or a string: the
      # term of a dashboard's own selector (`idEnvVariable`).
      env ? true,
      period ? null,
      per ? null,
      unit ?
        if per == "second" then
          "cps"
        else if per == "minute" then
          "cpm"
        else
          "short",
      w ? 8,
      h ? 9,
      min ? 0,
      max ? null,
      thresholds ? null,
      stack ? false,
      bars ? false,
      transformations ? [ ],
      overrides ? [ ],
      legendSort ? "Max",
      timeFrom ? null,
      links ? [ ],
      # CloudWatch's newest period of a Sum is still filling, so its last
      # value reads low; show the mean instead.
      legendCalcs ?
        if stat == "Sum" then
          [
            "max"
            "mean"
          ]
        else
          [
            "max"
            "lastNotNull"
          ],
    }:
    timeseries {
      inherit
        legendCalcs
        links
        overrides
        timeFrom
        title
        description
        unit
        w
        h
        min
        max
        thresholds
        stack
        bars
        transformations
        legendSort
        ;
      targets = [
        (search {
          inherit
            schema
            metric
            stat
            label
            terms
            env
            period
            per
            ;
        })
      ];
    };

  # A Grafana server-side math expression over other queries' series, joined
  # by series name (the `label` of each SEARCH).
  math = refId: expression: {
    inherit refId expression;
    datasource = {
      type = "__expr__";
      uid = "__expr__";
    };
    type = "math";
  };

  # A panel link to another AWS dashboard, keeping the time range, env and
  # filter.
  open = uid: title: [
    {
      inherit title;
      url = "/d/${uid}?\${__url_time_range}&\${__all_variables}";
    }
  ];

  # Warning and critical threshold lines.
  warnCrit = warn: crit: [
    {
      color = "orange";
      value = warn;
    }
    {
      color = "red";
      value = crit;
    }
  ];

  # Strip a resource name's type prefix and id suffix in series names:
  # "targetgroup/prod-x-tg/0123abcd" -> "prod-x-tg".
  renameByRegex = regex: renamePattern: {
    id = "renameByRegex";
    options = { inherit regex renamePattern; };
  };

  # A Markdown note.
  text =
    {
      content,
      w ? 24,
      h ? 3,
    }:
    {
      type = "text";
      title = "";
      gridPos = {
        inherit w h;
        x = 0;
        y = 0;
      };
      options = {
        mode = "markdown";
        inherit content;
      };
    };

  envVariable = {
    name = "env";
    label = "Environment";
    type = "custom";
    query = "prod : ${envTerms.prod}, dev : ${envTerms.dev}";
    current = {
      text = "prod";
      value = envTerms.prod;
    };
    options = [
      {
        text = "prod";
        value = envTerms.prod;
        selected = true;
      }
      {
        text = "dev";
        value = envTerms.dev;
        selected = false;
      }
    ];
    includeAll = false;
    multi = false;
  };

  # An Environment selector for resources whose dimensions carry no
  # environment (opaque ids): `prod` and `dev` are SEARCH terms naming them,
  # and `all`, the default, a term every series matches (a dimension name).
  # Its own variable name keeps the shared `env` value out when a dashboard
  # link carries the variables across.
  idEnvVariable =
    {
      name,
      all,
      prod,
      dev,
    }:
    let
      options = [
        {
          text = "all";
          value = all;
        }
        {
          text = "prod";
          value = prod;
        }
        {
          text = "dev";
          value = dev;
        }
      ];
    in
    {
      inherit name;
      label = "Environment";
      type = "custom";
      query = lib.concatMapStringsSep ", " (o: "${o.text} : ${o.value}") options;
      current = {
        text = "all";
        value = all;
      };
      options = map (o: o // { selected = o.text == "all"; }) options;
      includeAll = false;
      multi = false;
    };

  filterVariable = {
    name = "filter";
    label = "Filter";
    description = "CloudWatch search terms, matched against every dimension value: part of a name (cloud-storage), an exact name in double quotes, or OR / NOT.";
    type = "textbox";
    query = "";
    current = {
      text = "";
      value = "";
    };
  };

  # A dashboard of rows: [{ title, collapsed ? false, panels }].
  dashboard =
    {
      uid,
      title,
      description,
      rows,
      env ? true,
      time ? "now-6h",
      extraVariables ? [ ],
    }:
    {
      inherit uid title description;
      schemaVersion = 39;
      version = 1;
      editable = false;
      graphTooltip = 1;
      tags = [
        "macro"
        "aws"
      ];
      timezone = "browser";
      refresh = "";
      time = {
        from = time;
        to = "now";
      };
      timepicker.refresh_intervals = [
        "5m"
        "15m"
        "30m"
        "1h"
      ];
      links = [
        {
          title = "AWS dashboards";
          type = "dashboards";
          tags = [ "aws" ];
          asDropdown = true;
          includeVars = true;
          keepTime = true;
        }
      ];
      # `env`: true for the shared selector, false for none, or an
      # `idEnvVariable`.
      templating.list =
        (if builtins.isAttrs env then [ env ] else lib.optional env envVariable)
        ++ [ filterVariable ]
        ++ extraVariables;
      panels = layout rows;
    };
}
