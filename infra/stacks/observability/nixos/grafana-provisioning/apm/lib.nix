# Panels and queries the service pages share. Span metrics come from the
# sampler (infra/k8s/observability/cluster/modules/sampler): cumulative
# counters, so `rate`, summed over the `sampler` label; latency is a native
# histogram, `traces_spanmetrics_latency`, with exemplars.
{ lib }:
rec {
  prometheus = {
    type = "prometheus";
    uid = "prometheus";
  };
  tempo = {
    type = "tempo";
    uid = "tempo";
  };
  loki = {
    type = "loki";
    uid = "loki";
  };
  cloudwatch = {
    type = "cloudwatch";
    uid = "cloudwatch";
  };

  calls = "traces_spanmetrics_calls_total";
  latency = "traces_spanmetrics_latency";
  # Internal spans by name (`endpoint`), without `span_kind`.
  operationCalls = "traces_operations_calls_total";
  operationLatency = "traces_operations_latency";

  # Span kinds: what a service serves (requests and messages it handles),
  # what it calls, and its own work.
  served = ''span_kind=~"SPAN_KIND_(SERVER|CONSUMER)"'';
  outbound = ''span_kind=~"SPAN_KIND_(CLIENT|PRODUCER)"'';
  internal = ''span_kind="SPAN_KIND_INTERNAL"'';
  errored = ''status_code="STATUS_CODE_ERROR"'';
  fivexx = ''http_response_status_code=~"5.."'';
  # Spans that carry an HTTP status: the base a 5xx share is of, so messages
  # and spans without a response don't dilute it.
  http = ''http_response_status_code!=""'';

  sel = parts: "{${lib.concatStringsSep "," (lib.filter (p: p != "") parts)}}";
  rate =
    window: metric: parts:
    "rate(${metric}${sel parts}[${window}])";
  # Per second over each step, and over the whole range.
  perStep =
    by: metric: parts:
    "sum by (${by}) (${rate "$__rate_interval" metric parts})";
  perRange =
    by: metric: parts:
    "sum by (${by}) (${rate "$__range" metric parts})";
  quantile = q: inner: "histogram_quantile(${q}, ${inner})";
  # Seconds spent per second: how many requests are in flight on average.
  busyIn =
    metric: by: window: parts:
    "sum by (${by}) (histogram_sum(${rate window metric parts}))";
  busy = busyIn latency;
  share = part: whole: "(${part}) / (${whole})";
  orZero = part: whole: "(${part} or 0 * (${whole}))";

  target = refId: legendFormat: expr: {
    inherit refId legendFormat expr;
    datasource = prometheus;
  };
  instant =
    refId: legendFormat: expr:
    target refId legendFormat expr
    // {
      instant = true;
      range = false;
    };
  tableTarget =
    refId: expr:
    instant refId "" expr
    // {
      format = "table";
    };
  withExemplars = t: t // { exemplar = true; };

  series = title: description: unit: targets: {
    type = "timeseries";
    datasource = prometheus;
    inherit title description targets;
    fieldConfig.defaults = {
      inherit unit;
      min = 0;
      custom = {
        lineWidth = 2;
        fillOpacity = 0;
        showPoints = "never";
        spanNulls = false;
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
  stacked =
    title: description: unit: targets:
    lib.recursiveUpdate (series title description unit targets) {
      fieldConfig.defaults.custom = {
        fillOpacity = 25;
        lineWidth = 1;
        stacking.mode = "normal";
      };
    };
  # A dashed line for a comparison series (a week ago).
  dashed = matcher: {
    inherit matcher;
    properties = [
      {
        id = "custom.lineStyle";
        value = {
          fill = "dash";
          dash = [
            6
            6
          ];
        };
      }
      {
        id = "color";
        value = {
          mode = "fixed";
          fixedColor = "text";
        };
      }
    ];
  };

  stat = title: description: unit: targets: {
    type = "stat";
    datasource = prometheus;
    inherit title description targets;
    fieldConfig.defaults = {
      inherit unit;
      noValue = "–";
      color = {
        mode = "fixed";
        fixedColor = "text";
      };
    };
    options = {
      colorMode = "value";
      graphMode = "none";
      textMode = "value";
      reduceOptions.calcs = [ "lastNotNull" ];
    };
  };

  # One row per value of `key`, a column per query (instant, over the range).
  # `columns` is a list of { refId, title, unit, expr }.
  table =
    {
      title,
      description,
      key,
      columns,
      sortBy,
      links ? [ ],
    }:
    {
      type = "table";
      datasource = prometheus;
      inherit title description;
      targets = map (c: tableTarget c.refId c.expr) columns;
      transformations = [
        # Rows with the same key columns become one.
        {
          id = "merge";
          options = { };
        }
        {
          id = "organize";
          options = {
            excludeByName.Time = true;
            renameByName = lib.listToAttrs (
              map (c: {
                name = "Value #${c.refId}";
                value = c.title;
              }) columns
            );
            indexByName = lib.listToAttrs (
              lib.imap0 (i: k: {
                name = k;
                value = i;
              }) key
              ++ lib.imap0 (i: c: {
                name = c.title;
                value = lib.length key + i;
              }) columns
            );
          };
        }
      ];
      fieldConfig = {
        defaults.custom = {
          align = "auto";
          filterable = true;
        };
        overrides =
          map (c: {
            matcher = {
              id = "byName";
              options = c.title;
            };
            properties = [
              {
                id = "unit";
                value = c.unit;
              }
            ]
            ++ lib.optional (c.unit == "percentunit") {
              id = "custom.cellOptions";
              value = {
                type = "gauge";
                mode = "basic";
                valueDisplayMode = "text";
              };
            };
          }) columns
          ++ map (l: {
            matcher = {
              id = "byName";
              options = l.field;
            };
            properties = [
              {
                id = "links";
                value = [
                  {
                    inherit (l) title url;
                  }
                ];
              }
            ];
          }) links;
      };
      options = {
        showHeader = true;
        cellHeight = "sm";
        sortBy = [
          {
            displayName = sortBy;
            desc = true;
          }
        ];
        footer.show = false;
      };
    };

  traces = title: description: query: {
    type = "table";
    datasource = tempo;
    inherit title description;
    targets = [
      {
        refId = "A";
        datasource = tempo;
        queryType = "traceql";
        inherit query;
        limit = 20;
        spss = 3;
        tableType = "traces";
      }
    ];
  };

  text = content: {
    type = "text";
    title = "";
    options = {
      mode = "markdown";
      inherit content;
    };
  };

  # Placement: rows of lines of cells, each cell { x, w, h, panel }. A row is
  # { title, lines, collapsed ? false, lateIds ? false }: a collapsed one
  # queries its panels only once opened.
  at = x: w: h: panel: {
    inherit
      x
      w
      h
      panel
      ;
  };
  split =
    h: panels: lib.imap0 (i: at (i * (24 / lib.length panels)) (24 / lib.length panels) h) panels;
  whole = h: panel: [ (at 0 24 h panel) ];

  # Give each panel an id in reading order: a row, then the panels it holds.
  # Panels marked `lateId` are numbered after all others, so adding them
  # leaves the ids that links (`viewPanel`) may hold where they were.
  number =
    panels:
    let
      lateOf = p: p.lateId or false;
      flat = lib.concatMap (p: [ (lateOf p) ] ++ map lateOf (p.panels or [ ])) panels;
      early = lib.count (late: !late) flat;
      ids =
        (lib.foldl'
          (
            acc: late:
            if late then
              acc
              // {
                late = acc.late + 1;
                ids = acc.ids ++ [ (early + acc.late + 1) ];
              }
            else
              acc
              // {
                early = acc.early + 1;
                ids = acc.ids ++ [ (acc.early + 1) ];
              }
          )
          {
            early = 0;
            late = 0;
            ids = [ ];
          }
          flat
        ).ids;
      withId = i: p: removeAttrs p [ "lateId" ] // { id = lib.elemAt ids i; };
    in
    (lib.foldl'
      (acc: p: {
        i = acc.i + 1 + lib.length (p.panels or [ ]);
        panels = acc.panels ++ [
          (
            withId acc.i p
            // lib.optionalAttrs (p ? panels) { panels = lib.imap0 (j: withId (acc.i + 1 + j)) p.panels; }
          )
        ];
      })
      {
        i = 0;
        panels = [ ];
      }
      panels
    ).panels;

  layout =
    rows:
    number (
      (lib.foldl'
        (
          { y, panels }:
          row:
          let
            header = {
              type = "row";
              inherit (row) title;
              collapsed = row.collapsed or false;
              gridPos = {
                x = 0;
                inherit y;
                w = 24;
                h = 1;
              };
            };
            placed =
              lib.foldl'
                (
                  acc: line:
                  let
                    height = lib.foldl' lib.max 0 (map (cell: cell.h) line);
                  in
                  {
                    y = acc.y + height;
                    panels =
                      acc.panels
                      ++ map (
                        cell:
                        cell.panel
                        // {
                          gridPos = {
                            inherit (cell) x w h;
                            inherit (acc) y;
                          };
                        }
                      ) line;
                  }
                )
                {
                  y = y + 1;
                  panels = [ ];
                }
                row.lines;
          in
          {
            # A collapsed row takes one line and holds its panels, placed just
            # below it for when it opens; an open one is followed by them.
            y = if row.collapsed or false then y + 1 else placed.y;
            panels =
              if row.collapsed or false then
                panels
                ++ [ (header // { panels = map (p: p // { lateId = row.lateIds or false; }) placed.panels; }) ]
              else
                panels ++ [ (header // { panels = [ ]; }) ] ++ placed.panels;
          }
        )
        {
          y = 0;
          panels = [ ];
        }
        rows
      ).panels
    );

  queryVariable = name: label: query: {
    inherit name label query;
    type = "query";
    datasource = prometheus;
    definition = query;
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
  envVariable =
    queryVariable "env" "Environment"
      ''label_values(${calls}{deployment_environment!~"ci|local"}, deployment_environment)''
    // {
      current = {
        text = "dev";
        value = "dev";
      };
    };
}
