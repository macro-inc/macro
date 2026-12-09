# The "SLOs" dashboard and the on-call home dashboard, from objectives.nix.
#
# Both show each prod service's error budget over the last `windowDays` at
# the load balancer: the SLI and what is left of the budget, per objective.
# The SLOs dashboard adds the hourly burn rate and, for any environment, the
# same objectives measured from server spans. The home dashboard adds what is
# firing and what was deployed.
{ lib }:
let
  slo = import ./. { inherit lib; };
  inherit (slo) objectives windowDays;
  services = objectives.services;

  cloudwatch = {
    type = "cloudwatch";
    uid = "cloudwatch";
  };
  prometheus = {
    type = "prometheus";
    uid = "prometheus";
  };
  loki = {
    type = "loki";
    uid = "loki";
  };
  expr = {
    type = "__expr__";
    uid = "__expr__";
  };
  mixed = {
    type = "datasource";
    uid = "-- Mixed --";
  };

  apmUrl = env: service: "/d/apm-service?var-env=${env}&var-service=${service}";
  sloUrl = "/d/${slo.dashboardUid}";

  window = "${toString windowDays}d";
  hour = 3600;

  # The CloudWatch queries of one SLI: `<prefix>bad` or `<prefix>good`, and
  # `<prefix>total`, `period` seconds apart. Hidden ones still run for
  # server-side expressions, but not for CloudWatch's own metric math.
  albTargets =
    prefix: hide: service: kind: period:
    lib.mapAttrsToList (
      count: model:
      model
      // {
        refId = "${prefix}${count}";
        id = "${prefix}${count}";
        datasource = cloudwatch;
        inherit hide;
      }
    ) (lib.filterAttrs (_: model: model != { }) (slo.albCounts service kind period));

  sseTarget =
    refId: model:
    model
    // {
      inherit refId;
      datasource = expr;
    };
  sum =
    refId: input:
    sseTarget refId {
      type = "reduce";
      expression = input;
      reducer = "sum";
      hide = true;
    };

  # Targets giving `<prefix>sli` (the share of good requests over the panel's
  # range) and `<prefix>left` (the budget left), each one number.
  budgetTargets =
    prefix: showSli: service: kind:
    let
      good =
        if kind == "availability" then
          "(1 - \$${prefix}sum_bad / \$${prefix}sum_total)"
        else
          "(\$${prefix}sum_good / \$${prefix}sum_total)";
    in
    albTargets prefix true service kind hour
    ++ map (count: sum "${prefix}sum_${count}" "${prefix}${count}") (
      if kind == "availability" then
        [
          "bad"
          "total"
        ]
      else
        [
          "good"
          "total"
        ]
    )
    ++ [
      (sseTarget "${prefix}sli" {
        type = "math";
        expression = good;
        hide = !showSli;
      })
      (sseTarget "${prefix}left" {
        type = "math";
        expression = "1 - (1 - \$${prefix}sli) / ${slo.budgetOf service kind}";
      })
    ];

  # Red when the budget is spent, orange under a quarter, green above.
  budgetSteps = [
    {
      color = "red";
      value = null;
    }
    {
      color = "orange";
      value = 0;
    }
    {
      color = "green";
      value = 0.25;
    }
  ];
  # Red under the objective, green at or above it.
  sliSteps = service: kind: [
    {
      color = "red";
      value = null;
    }
    {
      color = "green";
      value = slo.objectiveOf service kind;
    }
  ];
  byRef = refId: properties: {
    matcher = {
      id = "byFrameRefID";
      options = refId;
    };
    inherit properties;
  };
  prop = id: value: { inherit id value; };

  links = service: [
    {
      title = "Service page (prod)";
      url = apmUrl "prod" service.service;
    }
    {
      title = "SLOs";
      url = sloUrl;
    }
  ];

  statPanel =
    attrs:
    {
      type = "stat";
      datasource = mixed;
      # Grafana ignores it when the dashboard's range is absolute (zoomed to
      # fixed dates); the SLOs dashboard's text says so. Hidden from the
      # header, which would cut the objective in the title.
      timeFrom = window;
      hideTimeOverride = true;
      options = {
        reduceOptions = {
          calcs = [ "lastNotNull" ];
          fields = "";
          values = false;
        };
        colorMode = "background";
        graphMode = "none";
        textMode = "value_and_name";
        justifyMode = "center";
        orientation = "vertical";
        wideLayout = true;
        showPercentChange = false;
      };
    }
    // attrs;

  # One objective: its SLI and budget left over `windowDays`.
  objectivePanel =
    service: kind: gridPos:
    statPanel {
      title =
        if kind == "availability" then
          "Availability ${slo.number service.availability} %"
        else
          "${slo.number service.latency.percent} % within ${slo.secondsText service.latency.seconds} s";
      description = "Over the last ${toString windowDays} days at the prod load balancer (${service.alb.targetGroup}); zoomed to fixed dates, over those dates. Budget left: 100 % with no bad requests, 0 % when they reach the ${slo.budgetOf service kind} the objective allows, negative past it. Change the objective in slo/objectives.nix.";
      inherit gridPos;
      links = links service;
      targets = budgetTargets "" true service kind;
      fieldConfig = {
        defaults = {
          unit = "percentunit";
          color.mode = "thresholds";
        };
        overrides = [
          (byRef "sli" [
            (prop "displayName" "${toString windowDays} days")
            (prop "decimals" 3)
            (prop "thresholds" {
              mode = "absolute";
              steps = sliSteps service kind;
            })
          ])
          (byRef "left" [
            (prop "displayName" "Budget left")
            (prop "decimals" 0)
            (prop "thresholds" {
              mode = "absolute";
              steps = budgetSteps;
            })
          ])
        ];
      };
    };

  # One service's budget left on both objectives, for the home dashboard.
  servicePanel =
    service: gridPos:
    statPanel {
      title = service.title;
      description = "Budget left over the last ${toString windowDays} days at the prod load balancer: ${slo.describe service "availability"}; ${slo.describe service "latency"}. Zoomed to fixed dates, it covers those dates instead.";
      inherit gridPos;
      links = links service;
      targets =
        budgetTargets "a_" false service "availability" ++ budgetTargets "l_" false service "latency";
      fieldConfig = {
        defaults = {
          unit = "percentunit";
          decimals = 0;
          color.mode = "thresholds";
          thresholds = {
            mode = "absolute";
            steps = budgetSteps;
          };
        };
        overrides = [
          (byRef "a_left" [ (prop "displayName" "Availability") ])
          (byRef "l_left" [ (prop "displayName" "Latency") ])
        ];
      };
      options = (statPanel { }).options // {
        textMode = "value_and_name";
        orientation = "horizontal";
      };
    };

  # Both objectives' burn rate per hour, from CloudWatch metric math.
  burnPanel =
    service: gridPos:
    let
      math = id: label: expression: {
        refId = id;
        inherit id label expression;
        datasource = cloudwatch;
        region = "us-east-1";
        period = toString hour;
        # Required on every query; math ignores it.
        statistic = "Sum";
        metricQueryType = 0;
        metricEditorMode = 1;
        queryMode = "Metrics";
      };
      sources =
        albTargets "a" false service "availability" hour ++ albTargets "l" false service "latency" hour;
    in
    {
      type = "timeseries";
      title = "Burn rate per hour";
      description = "How fast each objective spends its budget, hour by hour: at 1 it lasts exactly ${toString windowDays} days. Fast-burn alerts fire above 14.4 (one hour) and 6 (six hours), slow-burn above 3 (one day) and 1 (three days), each only while its short window agrees.";
      datasource = cloudwatch;
      inherit gridPos;
      targets = sources ++ [
        (math "aburn" "Availability" "FILL(abad, 0) / atotal / ${slo.budgetOf service "availability"}")
        (math "lburn" "Latency" "(ltotal - FILL(lgood, 0)) / ltotal / ${slo.budgetOf service "latency"}")
      ];
      # The math's inputs run unhidden, and are left out of the graph.
      fieldConfig.overrides = map (
        target:
        byRef target.refId [
          (prop "custom.hideFrom" {
            viz = true;
            legend = true;
            tooltip = true;
          })
        ]
      ) sources;
      fieldConfig.defaults = {
        unit = "none";
        min = 0;
        custom = {
          # Keep the budget's pace (1) in view.
          axisSoftMax = 1;
          drawStyle = "line";
          lineWidth = 1;
          fillOpacity = 10;
          showPoints = "never";
          spanNulls = false;
          thresholdsStyle.mode = "dashed";
        };
        thresholds = {
          mode = "absolute";
          steps = [
            {
              color = "transparent";
              value = null;
            }
            {
              color = "orange";
              value = 1;
            }
            {
              color = "red";
              value = 14.4;
            }
          ];
        };
      };
      options = {
        legend = {
          displayMode = "list";
          placement = "bottom";
          showLegend = true;
        };
        tooltip.mode = "multi";
      };
    };

  row = title: y: {
    type = "row";
    inherit title;
    collapsed = false;
    panels = [ ];
    gridPos = {
      x = 0;
      inherit y;
      w = 24;
      h = 1;
    };
  };
  # A row that holds its panels until opened, so they query only then. The
  # panels' y is where they land once opened, just below the row.
  collapsedRow =
    title: y: panels:
    row title y
    // {
      collapsed = true;
      inherit panels;
    };
  text = content: gridPos: {
    type = "text";
    title = "";
    inherit gridPos;
    options = {
      mode = "markdown";
      inherit content;
    };
  };

  # Panel ids, the panels of a collapsed row included.
  inherit (import ../apm/lib.nix { inherit lib; }) number;

  # ---- SLOs ---------------------------------------------------------------

  # One collapsed row per service: its CloudWatch queries run only when it is
  # opened.
  serviceRows = lib.imap0 (
    i: service:
    let
      y = 4 + i;
    in
    collapsedRow "${service.title} (${service.service})" y [
      (objectivePanel service "availability" {
        x = 0;
        y = y + 1;
        w = 5;
        h = 6;
      })
      (objectivePanel service "latency" {
        x = 5;
        y = y + 1;
        w = 5;
        h = 6;
      })
      (burnPanel service {
        x = 10;
        y = y + 1;
        w = 14;
        h = 6;
      })
    ]
  ) services;

  spansY = 4 + builtins.length services;

  # Server spans: one table row per service, for the chosen environment.
  spanSelector =
    extra:
    ''deployment_environment="$env",span_kind="SPAN_KIND_SERVER",http_response_status_code!=""${extra}'';
  serviceRegex = lib.concatMapStringsSep "|" (s: s.service) services;
  objectiveVector =
    kind:
    lib.concatMapStringsSep " or " (
      s:
      ''label_replace(vector(${slo.number (slo.percentOf s kind)} / 100),"service", "${s.service}", "", "")''
    ) services;
  requests = "sum by (service) (increase(traces_spanmetrics_calls_total{${spanSelector ",service=~\"${serviceRegex}\""}}[$__range]))";
  availabilitySli = "1 - (sum by (service) (increase(traces_spanmetrics_calls_total{${spanSelector '',service=~"${serviceRegex}",http_response_status_code=~"5.."''}}[$__range])) or ${requests} * 0) / ${requests}";
  latencySli = lib.concatMapStringsSep " or " (
    s:
    let
      latency = slo.spanLatency {
        selector = spanSelector '',service="${s.service}"'';
        range = "$__range";
        inherit (s.latency) seconds;
        by = "by (service) ";
      };
    in
    "(${latency.good} / ${latency.total})"
  ) services;
  left = sli: kind: "1 - (1 - (${sli})) / on (service) (1 - (${objectiveVector kind}))";
  instant = refId: expr: {
    inherit refId expr;
    datasource = prometheus;
    instant = true;
    range = false;
    format = "table";
  };
  column = name: displayName: unit: decimals: {
    matcher = {
      id = "byName";
      options = name;
    };
    properties = [
      (prop "displayName" displayName)
      (prop "unit" unit)
      (prop "decimals" decimals)
    ];
  };
  spansTable = {
    type = "table";
    title = "From server spans: $env";
    description = "Each service's objectives measured from its server spans with an HTTP status (Mimir traces_spanmetrics_*) over the dashboard's time range. Prod's alert rules read the load balancer until prod sends traces (alertSource in slo/objectives.nix).";
    datasource = prometheus;
    gridPos = {
      x = 0;
      y = spansY + 1;
      w = 24;
      h = 13;
    };
    targets = [
      (instant "requests" requests)
      (instant "availability" availabilitySli)
      (instant "availability_left" (left availabilitySli "availability"))
      (instant "latency" "(${latencySli})")
      (instant "latency_left" (left latencySli "latency"))
    ];
    transformations = [
      {
        id = "joinByField";
        options = {
          byField = "service";
          mode = "outer";
        };
      }
      {
        id = "organize";
        options = {
          excludeByName = {
            "Time 1" = true;
            "Time 2" = true;
            "Time 3" = true;
            "Time 4" = true;
            "Time 5" = true;
          };
          renameByName = { };
        };
      }
    ];
    fieldConfig = {
      defaults.custom = {
        align = "auto";
        cellOptions.type = "auto";
      };
      overrides = [
        {
          matcher = {
            id = "byName";
            options = "service";
          };
          properties = [
            (prop "displayName" "Service")
            (prop "links" [
              {
                title = "Service page";
                url = "/d/apm-service?var-env=$env&var-service=\${__value.raw}";
              }
            ])
          ];
        }
        (column "Value #requests" "Requests" "short" 0)
        (column "Value #availability" "Availability" "percentunit" 3)
        (column "Value #availability_left" "Availability budget left" "percentunit" 0)
        (column "Value #latency" "Within latency bound" "percentunit" 3)
        (column "Value #latency_left" "Latency budget left" "percentunit" 0)
      ];
    };
    options = {
      showHeader = true;
      cellHeight = "sm";
      sortBy = [
        {
          displayName = "Requests";
          desc = true;
        }
      ];
    };
  };

  envVariable = {
    name = "env";
    label = "Span environment";
    type = "query";
    datasource = prometheus;
    query = {
      qryType = 1;
      query = ''label_values(traces_spanmetrics_calls_total{span_kind="SPAN_KIND_SERVER"}, deployment_environment)'';
      refId = "env";
    };
    definition = ''label_values(traces_spanmetrics_calls_total{span_kind="SPAN_KIND_SERVER"}, deployment_environment)'';
    refresh = 2;
    current = {
      text = "prod";
      value = "prod";
    };
    sort = 1;
  };

  dashboardLinks = [
    {
      title = "Objectives (SLO.md)";
      type = "link";
      url = "https://github.com/macro-inc/macro/blob/main/infra/stacks/observability/nixos/grafana-provisioning/slo/SLO.md";
      targetBlank = true;
    }
    {
      title = "Runbook";
      type = "link";
      url = slo.runbookUrl;
      targetBlank = true;
    }
    {
      title = "SLO alert rules";
      type = "link";
      url = "/alerting/list?search=label:shadow%3Dslo";
    }
  ];

  sloDashboard = {
    uid = slo.dashboardUid;
    title = "SLOs";
    schemaVersion = 39;
    version = 1;
    editable = false;
    tags = [
      "macro"
      "prod"
      "slo"
    ];
    timezone = "browser";
    refresh = "5m";
    time = {
      from = "now-7d";
      to = "now";
    };
    description = "Each user-facing service's availability and latency objectives (slo/objectives.nix): ${toString windowDays}-day SLI and error budget at the prod load balancer, hourly burn rate, and the same objectives from server spans in any environment.";
    links = dashboardLinks;
    templating.list = [ envVariable ];
    panels = number (
      [
        (text
          "Each service has two objectives over a rolling ${toString windowDays} days, changed in [`slo/objectives.nix`](https://github.com/macro-inc/macro/blob/main/infra/stacks/observability/nixos/grafana-provisioning/slo/objectives.nix): requests without a 5xx, and requests answered within a bound. The tiles read the prod load balancer for the last ${toString windowDays} days while the time range is relative (Last 7 days); zoomed to fixed dates, they cover those dates instead. The burn rates follow the time range. Open a service's row for its tiles and burn rate; closed rows run no queries. Burn-rate rules (folder *SLOs*) are in shadow and never page: fast burns post to GoAlert's Notify service, slow burns only show in Grafana (the On call dashboard's SLO burn list, or this dashboard's SLO alert rules link)."
          {
            x = 0;
            y = 0;
            w = 24;
            h = 3;
          }
        )
        (row "Prod, at the load balancer" 3)
      ]
      ++ serviceRows
      ++ [
        (row "Server spans" spansY)
        spansTable
      ]
    );
  };

  # ---- Home -----------------------------------------------------------------

  alertList = title: filter: gridPos: {
    type = "alertlist";
    inherit title gridPos;
    options = {
      viewMode = "list";
      groupMode = "default";
      groupBy = [ ];
      maxItems = 50;
      sortOrder = 1;
      dashboardAlerts = false;
      alertName = "";
      alertInstanceLabelFilter = filter;
      datasource = "grafana";
      folder = null;
      showInstances = false;
      stateFilter = {
        firing = true;
        pending = true;
        noData = false;
        normal = false;
        error = true;
      };
    };
  };

  perRow = 6;
  tileW = 4;
  tileH = 4;
  budgetY = 9;
  budgetTiles = lib.imap0 (
    i: service:
    servicePanel service {
      x = lib.mod i perRow * tileW;
      y = budgetY + 1 + i / perRow * tileH;
      w = tileW;
      h = tileH;
    }
  ) services;
  deploysY = budgetY + 1;

  # Every service's deploys, as the service pages mark them (apm/deploys.nix):
  # `deployed` is the service name spans carry, `env` the short spelling of
  # its environment (prod or dev), and `span_env` the one its spans carry:
  # the Cloudflare workers send production or development, the web app
  # prod or development (VITE_OTEL_ENV in .github/workflows/build_web_app.yml).
  deploysQuery =
    (import ../apm/deploys.nix { inherit lib; }).logql {
      service = ".+";
      env = "";
    }
    + " | label_format env=`{{ regexReplaceAll \" .*\" .environments \"\" }}`"
    + ", span_env=`{{ if or (hasSuffix \"/ Deploy to Cloudflare\" .job) (and (hasPrefix \"Deploy Web App\" .job) (eq .workflow \"Deploy on Push\")) }}{{ regexReplaceAll \"^.* \" .environments \"\" }}{{ else }}{{ regexReplaceAll \" .*\" .environments \"\" }}{{ end }}`";
  deploysTable = {
    type = "table";
    title = "Deploys";
    description = "Successful deploy jobs in GitHub Actions, from CI telemetry in Loki, over the time range.";
    datasource = loki;
    gridPos = {
      x = 0;
      y = deploysY + 1;
      w = 24;
      h = 10;
    };
    targets = [
      {
        refId = "deploys";
        datasource = loki;
        expr = deploysQuery;
        queryType = "range";
        maxLines = 200;
      }
    ];
    transformations = [
      {
        id = "extractFields";
        options = {
          source = "labels";
          replace = true;
          keepTime = true;
        };
      }
      {
        id = "organize";
        options = {
          includeByName = {
            Time = true;
            env = true;
            deployed = true;
            job = true;
            head_sha = true;
            run_id = true;
            span_env = true;
          };
          indexByName = {
            Time = 0;
            env = 1;
            deployed = 2;
            job = 3;
            head_sha = 4;
            run_id = 5;
            span_env = 6;
          };
          renameByName = {
            env = "Environment";
            deployed = "Deployed";
            job = "Job";
            head_sha = "Commit";
            run_id = "Run";
          };
        };
      }
    ];
    fieldConfig = {
      defaults.custom = {
        align = "auto";
        cellOptions.type = "auto";
      };
      overrides = [
        {
          matcher = {
            id = "byName";
            options = "Deployed";
          };
          properties = [
            (prop "links" [
              {
                title = "Service page";
                url = "/d/apm-service?var-env=\${__data.fields.span_env}&var-service=\${__value.raw}&\${__url_time_range}";
              }
            ])
          ];
        }
        {
          # Only the Deployed column's link reads it.
          matcher = {
            id = "byName";
            options = "span_env";
          };
          properties = [ (prop "custom.hidden" true) ];
        }
        {
          matcher = {
            id = "byName";
            options = "Commit";
          };
          properties = [
            (prop "links" [
              {
                title = "Commit";
                url = "https://github.com/macro-inc/macro/commit/\${__value.raw}";
                targetBlank = true;
              }
            ])
            (prop "custom.width" 340)
          ];
        }
        {
          matcher = {
            id = "byName";
            options = "Run";
          };
          properties = [
            (prop "links" [
              {
                title = "Workflow run";
                url = "https://github.com/macro-inc/macro-internal/actions/runs/\${__value.raw}";
                targetBlank = true;
              }
            ])
          ];
        }
        {
          matcher = {
            id = "byName";
            options = "Environment";
          };
          properties = [
            (prop "custom.width" 110)
            (prop "custom.cellOptions" { type = "color-text"; })
            (prop "mappings" [
              {
                type = "value";
                options = {
                  prod = {
                    color = "purple";
                    index = 0;
                  };
                  dev = {
                    color = "blue";
                    index = 1;
                  };
                };
              }
            ])
          ];
        }
      ];
    };
    options = {
      showHeader = true;
      cellHeight = "sm";
      sortBy = [
        {
          displayName = "Time";
          desc = true;
        }
      ];
    };
  };

  homeDashboard = {
    uid = "home";
    title = "On call";
    schemaVersion = 39;
    version = 1;
    editable = false;
    tags = [
      "macro"
      "prod"
      "slo"
    ];
    timezone = "browser";
    refresh = "1m";
    time = {
      from = "now-24h";
      to = "now";
    };
    description = "The first page on call: what is firing, and in rows that query only when opened, every prod service's error budget and what was deployed.";
    links = [
      {
        title = "SLOs";
        type = "link";
        url = sloUrl;
      }
      {
        title = "Service page";
        type = "link";
        url = apmUrl "prod" "cloud-storage-service";
      }
      {
        title = "Prod alerts";
        type = "link";
        url = "/d/prod-alerts";
      }
      {
        title = "Alert rules";
        type = "link";
        url = "/alerting/list";
      }
      {
        title = "Runbook: SLO burn";
        type = "link";
        url = slo.runbookUrl;
        targetBlank = true;
      }
    ];
    panels = number ([
      (row "Firing now" 0)
      (alertList "Alerts" ''{shadow!="slo"}'' {
        x = 0;
        y = 1;
        w = 14;
        h = 8;
      })
      (alertList "SLO burn" ''{shadow="slo"}'' {
        x = 14;
        y = 1;
        w = 10;
        h = 8;
      })
      # Collapsed, so opening the page runs no queries: the SLO burn list
      # above already shows a budget that is burning.
      (collapsedRow "Error budget left, prod, last ${toString windowDays} days" budgetY budgetTiles)
      (collapsedRow "Deploys" deploysY [ deploysTable ])
    ]);
  };
in
{
  slo = sloDashboard;
  home = homeDashboard;
}
