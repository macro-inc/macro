# The connector service (Macro Connect's OAuth server and proxy, in its own
# AWS account): its "Connector" dashboard and its alert rules, which link to
# the dashboard's panels.
#
# It sends OTLP like a Macro ECS service: a per-task Alloy sidecar exports to
# otlp.macro-internal.com (privately, through the PrivateLink endpoint service
# in infra/k8s/observability/aws) and copies `deployment.environment` onto
# every data point, so its metrics carry `job="connector-service"` and
# `deployment_environment` (dev or prod). Ingest's Prometheus conversion names
# them from the OTel instruments: dots become underscores, counters end in
# `_total`, histograms in seconds in `_seconds` (`_bucket`, `_sum`,
# `_count`: explicit buckets, the SDK's default), and a unit in braces is
# dropped. The instruments, all cumulative:
#
# | OTel instrument | Mimir name | Labels |
# | --- | --- | --- |
# | connector.oauth.answers | connector_oauth_answers_total | endpoint, outcome |
# | connector.oauth.duration (s) | connector_oauth_duration_seconds | endpoint |
# | connector.consent.completions | connector_consent_completions_total | app, outcome |
# | connector.proxy.requests | connector_proxy_requests_total | app, kind, outcome |
# | connector.proxy.duration (s) | connector_proxy_duration_seconds | app, kind |
# | connector.refresh.attempts | connector_refresh_attempts_total | app, outcome |
# | connector.events.deliveries | connector_events_deliveries_total | outcome |
# | connector.events.pending (gauge) | connector_events_pending | |
# | connector.vault.failures | connector_vault_failures_total | op |
# | connector.kms.sign.failures | connector_kms_sign_failures_total | |
#
# HTTP RED comes from the span metrics (apm/lib.nix), as on the Service
# dashboard; logs are Loki's `service_name="connector-service"`.
#
# Rules: group "Connector" in folder Macro. Prod has the rate rules as
# warning/critical bands and the absolute ones as critical; dev has the
# absolute ones as warnings, which email the team (alerting.nix routes
# `environment=dev`). Prod criticals hold for 2 minutes before firing. None
# pages yet (`pages=false`): criticals notify GoAlert. The connector has no Datadog monitors, so no copy in
# infra/stacks/monitoring.
{ lib }:
let
  l = import ./apm/lib.nix { inherit lib; };
  inherit (l)
    target
    series
    stacked
    stat
    traces
    share
    orZero
    ;

  uid = "connector";
  service = "connector-service";

  # ---- Queries ----

  # Selector on the connector's own metrics in `env` ("$env" on the
  # dashboard, a fixed one in a rule).
  sel = env: extra: ''{job="${service}",deployment_environment="${env}"${extra}}'';
  sumRate =
    env: window: by: metric: extra:
    "sum by (${by}) (rate(${metric}${sel env extra}[${window}]))";
  sumIncrease =
    env: window: by: metric: extra:
    "sum by (${by}) (increase(${metric}${sel env extra}[${window}]))";
  histQuantile =
    env: q: by: metric: extra:
    "histogram_quantile(${q}, sum by (le${
      lib.optionalString (by != "") ", ${by}"
    }) (rate(${metric}_bucket${sel env extra}[$__rate_interval])))";

  answers = "connector_oauth_answers_total";
  oauthDuration = "connector_oauth_duration_seconds";
  completions = "connector_consent_completions_total";
  proxyRequests = "connector_proxy_requests_total";
  proxyDuration = "connector_proxy_duration_seconds";
  refreshes = "connector_refresh_attempts_total";
  deliveries = "connector_events_deliveries_total";
  pending = "connector_events_pending";
  vaultFailures = "connector_vault_failures_total";
  kmsFailures = "connector_kms_sign_failures_total";

  # OAuth answers the service failed (its `server_error`, `unavailable` and
  # OAuth's `temporarily_unavailable`), as opposed to the caller's mistakes.
  serverErrors = '',outcome=~"server_error|unavailable|temporarily_unavailable"'';

  # Span metrics of what the service serves (as apm/service.nix).
  spans = ''service="${service}",deployment_environment="$env",${l.served}'';
  spanRate = by: extra: "sum by (${by}) (rate(${l.calls}{${spans}${extra}}[$__rate_interval]))";

  dash = "/d/${uid}";

  # ---- Layout ----

  # Rows of lines of cells { w, h, panel }; each panel has its own `id`
  # (stable: the rules' panel links use them). Cells in a line sit side by
  # side from the left; a line is as tall as its tallest cell.
  cell = w: h: panel: { inherit w h panel; };
  layout =
    rows:
    (lib.foldl'
      (
        acc: row:
        let
          header = {
            type = "row";
            id = row.id;
            inherit (row) title;
            collapsed = false;
            panels = [ ];
            gridPos = {
              x = 0;
              y = acc.y;
              w = 24;
              h = 1;
            };
          };
          placed =
            lib.foldl'
              (
                a: line:
                let
                  height = lib.foldl' lib.max 0 (map (c: c.h) line);
                  # Each cell's x: the widths of the cells before it.
                  offsets = lib.genList (i: lib.foldl' builtins.add 0 (map (c: c.w) (lib.take i line))) (
                    lib.length line
                  );
                in
                {
                  y = a.y + height;
                  panels =
                    a.panels
                    ++ lib.zipListsWith (
                      x: c:
                      c.panel
                      // {
                        gridPos = {
                          inherit x;
                          inherit (c) w h;
                          y = a.y;
                        };
                      }
                    ) offsets line;
                }
              )
              {
                y = acc.y + 1;
                panels = [ ];
              }
              row.lines;
        in
        {
          y = placed.y;
          panels = acc.panels ++ [ header ] ++ placed.panels;
        }
      )
      {
        y = 0;
        panels = [ ];
      }
      rows
    ).panels;

  withId = id: panel: panel // { inherit id; };
  bars =
    panel:
    lib.recursiveUpdate panel {
      fieldConfig.defaults.custom = {
        drawStyle = "bars";
        fillOpacity = 80;
        stacking.mode = "normal";
      };
    };
  rangeStat =
    id: title: description: legend: expr:
    withId id (
      stat title description "short" [ (l.instant "A" legend "round(${expr})") ]
      // {
        options = (stat "" "" "short" [ ]).options // {
          textMode = "value_and_name";
        };
      }
    );

  # A share's axis: up to 5% unless the share is higher, so a share that is
  # 0 throughout draws 0-5% rather than Grafana's 0-100 (0-10000%).
  softShare =
    panel:
    if (panel.fieldConfig.defaults.unit or "") == "percentunit" then
      lib.recursiveUpdate panel { fieldConfig.defaults.custom.axisSoftMax = 0.05; }
    else
      panel;

  e = "$env";

  rows = [
    {
      id = 100;
      title = "HTTP (span metrics, every request before sampling)";
      lines = [
        [
          (cell 8 8 (
            withId 1 (
              stacked "Requests by endpoint" "Requests the service served per second, from its server spans."
                "reqps"
                [
                  (target "A" "{{endpoint}}" (spanRate "endpoint" ""))
                ]
            )
          ))
          (cell 8 8 (
            withId 2 (
              series "5xx share by endpoint" "Share of the endpoint's HTTP answers that were 5xx." "percentunit" [
                (target "A" "{{endpoint}}" (
                  let
                    all = spanRate "endpoint" ",${l.http}";
                  in
                  share (orZero (spanRate "endpoint" ",${l.fivexx}") all) all
                ))
              ]
            )
          ))
          (cell 8 8 (
            withId 3 (
              series "Latency" "Server span duration, every endpoint." "s" (
                map
                  (
                    q:
                    l.withExemplars (
                      target "p${q}" "p${q}" (l.quantile "0.${q}" "sum(rate(${l.latency}{${spans}}[$__rate_interval]))")
                    )
                  )
                  [
                    "50"
                    "95"
                    "99"
                  ]
              )
            )
          ))
        ]
      ];
    }
    {
      id = 101;
      title = "OAuth endpoints";
      lines = [
        [
          (cell 12 8 (
            withId 4 (
              stacked "Answers by endpoint and outcome"
                "Every answer of PAR, authorize, token, revoke, grants, providers and proxy, by how it ended (`ok`, an OAuth error code or the service's error kind)."
                "reqps"
                [
                  (target "A" "{{endpoint}} {{outcome}}" (
                    sumRate e "$__rate_interval" "endpoint, outcome" answers ""
                  ))
                ]
            )
          ))
          (cell 12 8 (
            withId 5 (
              series "Server error share by endpoint"
                "Share of the endpoint's answers that were the service's failure (server_error, unavailable, temporarily_unavailable). On `proxy`, `unavailable` is usually the vendor not answering. Alerts: connector-oauth-5xx (every endpoint but proxy)."
                "percentunit"
                [
                  (target "A" "{{endpoint}}" (
                    let
                      all = sumRate e "$__rate_interval" "endpoint" answers "";
                    in
                    share (orZero (sumRate e "$__rate_interval" "endpoint" answers serverErrors) all) all
                  ))
                ]
            )
          ))
        ]
        [
          (cell 12 8 (
            withId 6 (
              series "Non-ok share by endpoint"
                "Share of answers that were anything but `ok`, the caller's mistakes included."
                "percentunit"
                [
                  (target "A" "{{endpoint}}" (
                    let
                      all = sumRate e "$__rate_interval" "endpoint" answers "";
                    in
                    share (orZero (sumRate e "$__rate_interval" "endpoint" answers '',outcome!="ok"'') all) all
                  ))
                ]
            )
          ))
          (cell 12 8 (
            withId 7 (
              series "Answer latency p95 by endpoint" "" "s" [
                (target "A" "{{endpoint}}" (histQuantile e "0.95" "endpoint" oauthDuration ""))
              ]
            )
          ))
        ]
      ];
    }
    {
      id = 102;
      title = "Connect and consent";
      lines = [
        [
          (cell 6 8 (
            rangeStat 8 "Completions in range" "Vendor callbacks that finished a connect, by outcome."
              "{{outcome}}"
              (sumIncrease e "$__range" "outcome" completions "")
          ))
          (cell 18 8 (
            withId 9 (
              bars (
                series "Completions by app and outcome" "Finished connects per step." "short" [
                  (target "A" "{{app}} {{outcome}}" (sumIncrease e "$__rate_interval" "app, outcome" completions ""))
                ]
              )
            )
          ))
        ]
      ];
    }
    {
      id = 103;
      title = "Proxy";
      lines = [
        [
          (cell 12 8 (
            withId 10 (
              stacked "Requests by app and outcome"
                "REST and MCP calls through the proxy. Outcomes: ok, upstream_4xx, upstream_5xx, denied, error."
                "reqps"
                [
                  (target "A" "{{app}} {{outcome}}" (sumRate e "$__rate_interval" "app, outcome" proxyRequests ""))
                ]
            )
          ))
          (cell 12 8 (
            withId 11 (
              series "Upstream 5xx share by app"
                "Share of the app's proxied requests its vendor answered 5xx. Alerts: connector-proxy-upstream-5xx."
                "percentunit"
                [
                  (target "A" "{{app}}" (
                    let
                      all = sumRate e "$__rate_interval" "app" proxyRequests "";
                    in
                    share (orZero (sumRate e "$__rate_interval" "app" proxyRequests
                      '',outcome="upstream_5xx"''
                    ) all) all
                  ))
                ]
            )
          ))
        ]
        [
          (cell 12 8 (
            withId 12 (
              series "Latency p50 by app and kind" "Through the proxy, the vendor's time included." "s" [
                (target "A" "{{app}} {{kind}}" (histQuantile e "0.5" "app, kind" proxyDuration ""))
              ]
            )
          ))
          (cell 12 8 (
            withId 13 (
              series "Latency p95 by app and kind" "" "s" [
                (target "A" "{{app}} {{kind}}" (histQuantile e "0.95" "app, kind" proxyDuration ""))
              ]
            )
          ))
        ]
        [
          (cell 24 6 (
            withId 14 (
              stacked "Denied and errored by app"
                "`denied`: the grant doesn't allow the call; `error`: no answer from the vendor (unreachable or timed out) or the proxy's own failure."
                "reqps"
                [
                  (target "A" "{{app}} {{outcome}}" (
                    sumRate e "$__rate_interval" "app, outcome" proxyRequests '',outcome=~"denied|error"''
                  ))
                ]
            )
          ))
        ]
      ];
    }
    {
      id = 104;
      title = "Token refresh";
      lines = [
        [
          (cell 12 8 (
            withId 15 (
              bars (
                series "Refreshes by outcome"
                  "ok, invalid_grant (the user revoked access or the vendor expired it: reconnect), error (the service or vendor failed)."
                  "short"
                  [
                    (target "A" "{{outcome}}" (sumIncrease e "$__rate_interval" "outcome" refreshes ""))
                  ]
              )
            )
          ))
          (cell 12 8 (
            withId 16 (
              series "Failure share by app"
                "Share of the app's refreshes that ended `error`. Alerts: connector-refresh-failures."
                "percentunit"
                [
                  (target "A" "{{app}}" (
                    let
                      all = sumRate e "$__rate_interval" "app" refreshes "";
                    in
                    share (orZero (sumRate e "$__rate_interval" "app" refreshes '',outcome="error"'') all) all
                  ))
                ]
            )
          ))
        ]
      ];
    }
    {
      id = 105;
      title = "Security event (SET) delivery";
      lines = [
        [
          (cell 6 8 (
            rangeStat 17 "Deliveries in range" "" "{{outcome}}" (
              sumIncrease e "$__range" "outcome" deliveries ""
            )
          ))
          (cell 9 8 (
            withId 18 (
              bars (
                series "Deliveries by outcome"
                  "delivered, retry (will be tried again), gave_up (dropped after the last retry). Alerts: connector-events-gave-up."
                  "short"
                  [
                    (target "A" "{{outcome}}" (sumIncrease e "$__rate_interval" "outcome" deliveries ""))
                  ]
              )
            )
          ))
          (cell 9 8 (
            withId 19 (
              series "Pending events"
                "Undelivered events, the most any task reported. Alerts: connector-events-backlog."
                "short"
                [
                  (target "A" "pending" "max(${pending}${sel e ""})")
                ]
            )
          ))
        ]
      ];
    }
    {
      id = 106;
      title = "Vault and KMS";
      lines = [
        [
          (cell 12 6 (
            withId 20 (
              bars (
                series "Vault failures by operation"
                  "Sealing or opening a stored credential failed. Alerts: connector-vault-failures."
                  "short"
                  [
                    (target "A" "{{op}}" (sumIncrease e "$__rate_interval" "op" vaultFailures ""))
                  ]
              )
            )
          ))
          (cell 12 6 (
            withId 21 (
              bars (
                series "KMS signing failures" "Signing a token with KMS failed. Alerts: connector-kms-failures."
                  "short"
                  [
                    (target "A" "failures" (sumIncrease e "$__rate_interval" "" kmsFailures ""))
                  ]
              )
            )
          ))
        ]
      ];
    }
    {
      id = 107;
      title = "Traces and logs";
      lines = [
        [
          (cell 12 9 (
            withId 22 (
              traces "Errors" "The latest traces with an error in the connector."
                ''{resource.service.name="${service}" && .deployment.environment="$env" && status=error}''
            )
          ))
          (cell 12 9 (
            withId 23 (
              traces "Slow requests" "The latest requests it served that took a second or more."
                ''{resource.service.name="${service}" && .deployment.environment="$env" && kind=server && duration > 1s}''
            )
          ))
        ]
        [
          (cell 24 6 (
            withId 24 {
              type = "timeseries";
              datasource = l.loki;
              title = "Logs by level";
              targets = [
                {
                  refId = "A";
                  datasource = l.loki;
                  expr = ''sum by (detected_level) (count_over_time({service_name="${service}", deployment_environment="$env"} [$__auto]))'';
                  legendFormat = "{{detected_level}}";
                }
              ];
              fieldConfig.defaults.custom = {
                drawStyle = "bars";
                fillOpacity = 80;
                stacking.mode = "normal";
              };
            }
          ))
        ]
        [
          (cell 24 12 (
            withId 25 {
              type = "logs";
              datasource = l.loki;
              title = "Logs";
              description = "Newest first. Filter with the search box; a line's trace id opens its trace. `connector.oauth` lines are one per OAuth answer.";
              targets = [
                {
                  refId = "A";
                  datasource = l.loki;
                  expr = ''{service_name="${service}", deployment_environment="$env"} |~ "$search"'';
                }
              ];
              options = {
                showTime = true;
                wrapLogMessage = true;
                sortOrder = "Descending";
                enableLogDetails = true;
                prettifyLogMessage = false;
              };
            }
          ))
        ]
      ];
    }
  ];

  dashboard = {
    inherit uid;
    title = "Connector";
    schemaVersion = 39;
    version = 1;
    editable = false;
    tags = [
      "macro"
      "connector"
    ];
    timezone = "browser";
    refresh = "1m";
    time = {
      from = "now-6h";
      to = "now";
    };
    description = "The connector service (Macro Connect): HTTP, OAuth answers, connects, the proxy, token refresh, security event delivery, vault and KMS, traces and logs. Metric names: infra/stacks/observability/nixos/grafana-provisioning/connector.nix.";
    links = [
      {
        title = "Service (APM)";
        type = "link";
        url = "/d/apm-service?var-env=$env&var-service=${service}";
        keepTime = true;
      }
      {
        title = "Traces in Explore";
        type = "link";
        url = "/explore?left=${
          lib.escapeURL (
            builtins.toJSON {
              datasource = "tempo";
              queries = [
                {
                  refId = "A";
                  datasource = l.tempo;
                  queryType = "traceql";
                  query = ''{resource.service.name="${service}" && .deployment.environment="$env"}'';
                }
              ];
            }
          )
        }";
        keepTime = true;
      }
    ];
    templating.list = [
      {
        name = "env";
        label = "Environment";
        type = "custom";
        query = "prod,dev";
        options =
          map
            (v: {
              text = v;
              value = v;
              selected = v == "prod";
            })
            [
              "prod"
              "dev"
            ];
        current = {
          text = "prod";
          value = "prod";
        };
      }
      {
        name = "search";
        label = "Log search";
        type = "textbox";
        query = "";
      }
    ];
    panels = map softShare (layout rows);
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

  # A rule: query A (instant, in `environment`), reduced to its last value
  # per series (B), compared in C. Bands as alerting.nix's prod rules:
  # warning between `warning` and `critical`, critical past `critical`.
  rule =
    alert:
    {
      environment,
      severity,
      condition,
    }:
    {
      uid = "${alert.uid}${lib.optionalString (environment != "prod") "-${environment}"}-${
        if severity == "critical" then "crit" else "warn"
      }";
      title = "[${lib.toUpper environment}] ${alert.title} (${severity})";
      condition = "C";
      # Prod criticals hold for 2 minutes, so a one-evaluation flap doesn't
      # notify; the rest fire on the first evaluation.
      for = alert.for or (if environment == "prod" && severity == "critical" then "2m" else "0s");
      # A query with no series (nothing happened) is fine; the no-data rule
      # makes its own series.
      noDataState = "OK";
      execErrState = "Error";
      isPaused = false;
      labels = {
        inherit environment severity service;
        pages = "false";
      };
      annotations = {
        summary = alert.title;
        inherit (alert) description;
        panel_url = ''{{ reReplaceAll "/$" "" externalURL }}${dash}?var-env=${environment}&viewPanel=${toString alert.panelId}'';
        __dashboardUid__ = uid;
        __panelId__ = toString alert.panelId;
      };
      data = [
        {
          refId = "A";
          datasourceUid = "prometheus";
          relativeTimeRange = {
            from = alert.window;
            to = 0;
          };
          model = {
            refId = "A";
            expr = alert.expr environment;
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
          expression = condition;
        })
      ];
    };

  # Prod: critical past `critical`, and warning in the band below it when the
  # alert has `warning`. Dev: one warning past `devWarning` (default
  # `critical`), for alerts with `dev = true`.
  rulesOf =
    alert:
    let
      num = builtins.toJSON;
    in
    [
      (rule alert {
        environment = "prod";
        severity = "critical";
        condition = "is_number($B) && $B > ${num alert.critical}";
      })
    ]
    ++ lib.optional (alert ? warning) (
      rule alert {
        environment = "prod";
        severity = "warning";
        condition = "is_number($B) && $B > ${num alert.warning} && $B <= ${num alert.critical}";
      }
    )
    ++ lib.optional (alert.dev or false) (
      rule alert {
        environment = "dev";
        severity = "warning";
        condition = "is_number($B) && $B > ${num (alert.devWarning or alert.critical)}";
      }
    );

  # A share of `part` in all of `metric` (both narrowed by `scope`) over
  # `window`, kept only once `part` saw at least `min` events, so one failure
  # in a quiet window doesn't fire.
  shareOver =
    window: by: metric: scope: part: min: env:
    let
      w = "${toString window}s";
      inc = extra: sumIncrease env w by metric "${scope}${extra}";
    in
    "(${inc part}) / (${inc ""}) and on (${by}) (${inc part}) >= ${toString min}";

  alerts = [
    {
      uid = "connector-oauth-5xx";
      title = "Connector OAuth endpoint failing";
      panelId = 5;
      window = 600;
      # Not `proxy`: there `unavailable` is mostly a vendor not answering,
      # which connector-proxy-upstream-5xx and the proxy panels cover.
      expr = shareOver 600 "endpoint" answers '',endpoint!="proxy"'' serverErrors 5;
      warning = 0.01;
      critical = 0.05;
      description = "{{ $labels.endpoint }}: {{ humanizePercentage $values.B.Value }} of its answers in 10 minutes were the service's own failure (server_error, unavailable, temporarily_unavailable; proxy is left out, its vendor failures have their own alert). Its logs (`connector.oauth`, outcome and status) and error traces are on the dashboard.";
    }
    {
      uid = "connector-proxy-upstream-5xx";
      title = "Connector proxy: vendor answering 5xx";
      panelId = 11;
      window = 900;
      expr = shareOver 900 "app" proxyRequests "" '',outcome="upstream_5xx"'' 10;
      warning = 0.05;
      critical = 0.2;
      description = "{{ $labels.app }}: {{ humanizePercentage $values.B.Value }} of proxied requests in 15 minutes got a 5xx from the vendor. Usually the vendor's outage; check its status page before the connector.";
    }
    {
      uid = "connector-refresh-failures";
      title = "Connector token refresh failing";
      panelId = 16;
      window = 1800;
      expr = shareOver 1800 "app" refreshes "" '',outcome="error"'' 5;
      warning = 0.1;
      critical = 0.3;
      description = "{{ $labels.app }}: {{ humanizePercentage $values.B.Value }} of token refreshes in 30 minutes failed (`error`, not a revoked grant). Connections stop working once their access tokens expire.";
    }
    {
      uid = "connector-events-gave-up";
      title = "Connector gave up delivering security events";
      panelId = 18;
      window = 900;
      expr = env: sumIncrease env "15m" "" deliveries '',outcome="gave_up"'';
      critical = 0;
      dev = true;
      description = "{{ humanize $values.B.Value }} security events (SETs) were dropped in 15 minutes after their last retry: a receiver never heard of a revocation or change. Its logs name the receiver.";
    }
    {
      uid = "connector-events-backlog";
      title = "Connector security event backlog";
      panelId = 19;
      window = 900;
      # The fewest pending in 15 minutes: a backlog that stays.
      expr = env: "min_over_time(max(${pending}${sel env ""})[15m:1m])";
      warning = 100;
      critical = 1000;
      description = "At least {{ humanize $values.B.Value }} security events stayed undelivered for 15 minutes. Check delivery outcomes and the receivers' answers.";
    }
    {
      uid = "connector-vault-failures";
      title = "Connector vault failures";
      panelId = 20;
      window = 600;
      expr = env: sumIncrease env "10m" "op" vaultFailures "";
      critical = 0;
      dev = true;
      description = "{{ humanize $values.B.Value }} vault {{ $labels.op }} failures in 10 minutes: stored credentials can't be sealed or opened, so connects or calls fail.";
    }
    {
      uid = "connector-kms-failures";
      title = "Connector KMS signing failures";
      panelId = 21;
      window = 600;
      expr = env: sumIncrease env "10m" "" kmsFailures "";
      critical = 0;
      dev = true;
      description = "{{ humanize $values.B.Value }} KMS signing failures in 10 minutes: the connector can't sign tokens, so OAuth answers fail.";
    }
    {
      uid = "connector-no-data";
      title = "No telemetry from the connector";
      panelId = 19;
      window = 600;
      # 1 when the connector sent metrics in the last week but none in 10
      # minutes; nothing otherwise, so it stays quiet before its first data
      # and once it has been gone a week. `connector.events.pending` is
      # reported every export by every task, traffic or not.
      expr =
        env:
        "vector(1) unless on () count(last_over_time(${pending}${sel env ""}[10m])) and on () count(last_over_time(${pending}${sel env ""}[7d]))";
      critical = 0;
      dev = true;
      description = "connector-service has sent no metrics for 10 minutes. Either its tasks are down or the path to Grafana is (its Alloy sidecar, the PrivateLink endpoint, the private ingest NLB, the bearer token).";
    }
  ];
in
{
  inherit dashboard;

  group = {
    orgId = 1;
    name = "Connector";
    folder = "Macro";
    interval = "1m";
    rules = lib.concatMap rulesOf alerts;
  };
}
