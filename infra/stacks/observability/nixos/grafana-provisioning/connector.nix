# The connector service (Macro Connect's OAuth server and proxy, in its own
# AWS account): its metrics dashboard, "Connect / Metrics" (connect.nix has
# the folder's home, logs and traces dashboards), and its alert rules, which
# link to the dashboard's panels. `/d/connector`, the dashboard's first uid,
# stays a copy of it so links already sent (alerts, docs) still open.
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
# dashboard; logs are Loki's `service_name="connector-service"`: the
# service's JSON lines (FireLens to the sidecar), so fields need `| json`.
# The sidecar's ECS task metrics (`ecs_task_*`, by `aws_ecs_task_arn`) carry
# the same `job` and `deployment_environment`, as on the Service dashboard.
#
# Rules: group "Connector" in folder Macro. Prod has the rate rules as
# warning/critical bands and the absolute ones as critical; dev has the
# absolute ones as warnings, which email the team (alerting.nix routes
# `environment=dev`). Prod criticals hold for 2 minutes before firing.
# Criticals notify GoAlert; those with `pages = true` page. Every connector
# signal rides its Alloy sidecar and Grafana can't read the connect
# account's CloudWatch, so no rule pages on missing telemetry:
# connector-no-data is a prod warning, and the running-tasks rule counts
# only while some task still reports.
#
# The `dd-` rules port Connect's Datadog monitors (the connect repo's
# infra/monitoring/connector-service.ts, never deployed; Datadog is off for
# Connect, so they have no Datadog copy and run as the real alerts, not in
# shadow): the same thresholds and paging, prod only (Datadog's dev copies
# notified no one). Each says what its query reads in place of Datadog's.
# Not ported, since Grafana can't read the connect account's CloudWatch
# (the `cloudwatch` datasource reads Macro's) or a span field's value:
# connector-edge-5xx and connector-alb-5xx-spike (ALB), connector-waf-blocked-spike
# (WAF), connector-rds-cpu and connector-rds-storage (RDS), and
# connector-housekeeping-lag (`connector.refresh_due`'s
# `oldest_due_age_seconds`, a span field no metric or log line carries).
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

  uid = "connect-metrics";
  service = "connector-service";
  c = import ./connect-lib.nix { inherit lib; };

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

  # The private API's server spans in `env`: every endpoint but the public
  # pages' GET routes and the health check, as Datadog's monitor split them.
  # A hosted form's `POST /connect/{session_code}` counts here, as there.
  privateApi =
    env:
    ''service="${service}",deployment_environment="${env}",${l.served},endpoint!~"GET /(connect|v1/oauth)/.*|GET /installed|GET /health"'';
  # Datadog's private API 5xx rate: 5xx over requests plus 20, so a handful
  # of requests can't make a rate.
  privateApi5xx =
    env: window:
    "sum(increase(${l.calls}{${privateApi env},${l.fivexx}}[${window}])) / (sum(increase(${l.calls}{${privateApi env}}[${window}])) + 20)";

  # Loki: the service's log lines in `env`.
  logs = env: ''{service_name="${service}", deployment_environment="${env}"}'';
  # The vault's KMS failures, by the lines vault.rs logs for them.
  kmsLines = ''|~ "sealing a credential failed|a sealed credential didn't open"'';
  # Scheduled rounds that failed (services/connector_service/src/scheduler.rs),
  # by `job` (refresh_due, expire_sessions, deliver_events, ...).
  roundFailures =
    env: window:
    ''sum by (round_job) (count_over_time(${logs env} |= "scheduled round failed; retrying next round" | json round_job="job" [${window}]))'';

  # Datadog's refresh failure rate per app: failures over refreshes plus 10.
  refreshFailureRate =
    env: window:
    "${sumIncrease env window "app" refreshes '',outcome="error"''} / (${
      sumIncrease env window "app" refreshes ""
    } + 10)";

  # ECS tasks reporting the sidecar's task metrics.
  taskMetric = "ecs_task_cpu_utilized_None";
  runningTasks =
    env: "count(count by (aws_ecs_task_arn) (last_over_time(${taskMetric}${sel env ""}[2m])))";
  ecsTask = expr: ''label_replace(${expr}, "task", "$1", "aws_ecs_task_arn", ".*/(.{8}).*")'';
  # Tasks whose task metrics are new in the last 5 minutes: a deploy, a
  # scale-up or a crashed task replaced (as apm/service.nix's Tasks panel).
  # It reads the sidecar too, so a deploy whose tasks lost the sidecar shows
  # no start, only the telemetry gap after it.
  tasksStarted =
    env:
    let
      tasks = offset: "count by (aws_ecs_task_arn) (${taskMetric}${sel env ""}${offset})";
    in
    "count(${tasks ""} unless ${tasks " offset 5m"})";
  # 1 while the connector sends no metrics (`connector.events.pending`,
  # reported every export by every task) but did in the day before: the
  # sidecar or the path to Grafana is gone, or every task is.
  telemetryGap =
    env: lookback:
    "vector(1) unless on () count(last_over_time(${pending}${sel env ""}[2m])) and on () count(last_over_time(${pending}${sel env ""}[${lookback}]))";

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
  lokiBars =
    title: description: legend: expr:
    bars (
      series title description "short" [ ]
      // {
        datasource = l.loki;
        targets = [
          {
            refId = "A";
            datasource = l.loki;
            inherit expr;
            legendFormat = legend;
          }
        ];
      }
    );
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
        [
          (cell 12 8 (
            withId 29 (
              series "Private API 5xx rate (10 minutes)"
                "5xx answers over requests plus 20 in the 10 minutes to each point, for every endpoint but the public pages' GETs and /health: the agent harness and document storage calling in. 503 is `Unavailable` (KMS, the database or a vendor down). Alerts: dd-connector-private-api-5xx (warning 2%, critical 5%)."
                "percentunit"
                [ (target "A" "5xx rate" (privateApi5xx e "10m")) ]
            )
          ))
          (cell 12 8 (
            withId 33 (
              stacked "Private API 5xx by endpoint" "" "reqps" [
                (target "A" "{{endpoint}}" (
                  "sum by (endpoint) (rate(${l.calls}{${privateApi e},${l.fivexx}}[$__rate_interval]))"
                ))
              ]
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
              series "Failure rate by app (30 minutes)"
                "The app's refreshes that ended `error` (the vendor errored, timed out or answered something unreadable; not a revoked grant) over its refreshes plus 10, in the 30 minutes to each point. Alerts: connector-refresh-failures (warning 10%, critical 20%)."
                "percentunit"
                [
                  (target "A" "{{app}}" (refreshFailureRate e "30m"))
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
        [
          (cell 12 6 (
            withId 30 (
              lokiBars "Vault KMS errors (log lines)"
                "The vault's `sealing a credential failed` and `a sealed credential didn't open` lines: a KMS call failed. An outage or throttling fails calls with 503; a refusal (key policy, role, encryption context) reads as needing reauth. Expected while a grant cut runbook is in progress. Alerts: dd-connector-kms-errors (pages)."
                "{{message}}"
                "sum by (message) (count_over_time(${logs e} ${kmsLines} | json message=\"message\" [$__auto]))"
            )
          ))
          (cell 12 6 (
            withId 31 (
              lokiBars "Scheduled round failures by job"
                "`scheduled round failed; retrying next round`, by job: refresh_due failing lets tokens expire unrefreshed, deliver_events failing means Macro misses connection changes. Usually the database. Alerts: dd-connector-scheduler-failing."
                "{{round_job}}"
                (roundFailures e "$__auto")
            )
          ))
        ]
      ];
    }
    {
      id = 108;
      title = "ECS tasks (the sidecar's task metrics)";
      lines = [
        [
          (cell 8 8 (
            withId 26 (
              series "CPU by task" "Of the task's reserved CPU." "percent" [
                (target "A" "{{task}}" (
                  ecsTask "100 * sum by (aws_ecs_task_arn) (ecs_task_cpu_utilized_None${sel e ""}) / sum by (aws_ecs_task_arn) (ecs_task_cpu_reserved_None${sel e ""})"
                ))
              ]
            )
          ))
          (cell 8 8 (
            withId 27 (
              series "Memory by task" "Of the task's reserved memory." "percent" [
                (target "A" "{{task}}" (
                  ecsTask "100 * sum by (aws_ecs_task_arn) (ecs_task_memory_utilized_Megabytes${sel e ""}) / sum by (aws_ecs_task_arn) (ecs_task_memory_reserved_Megabytes${sel e ""})"
                ))
              ]
            )
          ))
          (cell 8 8 (
            withId 28 (
              series "Running tasks"
                "Tasks whose Alloy sidecar reported task metrics in the last 2 minutes, and tasks that started (new in 5 minutes). A task without a sidecar, or whose sidecar can't reach Grafana, doesn't count: when this drops to nothing with no task starting first, suspect the sidecar or the task definition before the tasks (the Telemetry gap annotation marks it). Alerts: dd-connector-task-count (pages under 2 while telemetry still arrives), connector-no-data (no telemetry at all)."
                "short"
                [
                  (target "A" "running" (runningTasks e))
                  (target "B" "started" (tasksStarted e))
                ]
            )
          ))
        ]
      ];
    }
  ];

  dashboard = {
    inherit uid;
    title = "Connect / Metrics";
    schemaVersion = 39;
    version = 1;
    editable = false;
    tags = [
      "macro"
      "connect"
      "connector"
    ];
    timezone = "browser";
    refresh = "1m";
    time = {
      from = "now-6h";
      to = "now";
    };
    description = "The connector service (Macro Connect): HTTP and the private API, OAuth answers, connects, the proxy, token refresh, security event delivery, vault and KMS, scheduled rounds and ECS tasks. Logs and traces have their own Connect dashboards. Metric names: infra/stacks/observability/nixos/grafana-provisioning/connector.nix.";
    links = c.links ++ [
      {
        title = "Service (APM)";
        type = "link";
        url = "/d/apm-service?var-env=$env&var-service=${service}";
        keepTime = true;
      }
    ];
    templating.list = [ c.envVariable ];
    # Connect deploys from its own repo, which reports no deploy jobs to
    # Grafana, so deploys show as their tasks starting; a telemetry gap marks
    # the time the connector sent nothing (a deploy that dropped the sidecar
    # shows as a gap with no start before it).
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
      {
        name = "Tasks started";
        enable = true;
        iconColor = "#8F3BB8";
        datasource = l.prometheus;
        expr = tasksStarted e;
        step = "1m";
        titleFormat = "Connector tasks started (deploy, scale-up or replaced task)";
        textFormat = "";
        useValueForTime = false;
      }
      {
        name = "Telemetry gap";
        enable = true;
        iconColor = "#E02F44";
        datasource = l.prometheus;
        expr = telemetryGap e "1d";
        step = "1m";
        titleFormat = "No connector telemetry: sidecar, task definition or ingest path (tasks may be running)";
        textFormat = "";
        useValueForTime = false;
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

  # A rule: query A (in `environment`), reduced per series (B, its last
  # value unless the alert names a `reducer`), compared in C. Query A is
  # Mimir's unless `source = "loki"`; it is instant unless the alert has a
  # `step`, which makes it a range query over `window` at that step (B then
  # reduces the points). Bands as alerting.nix's prod rules: warning between
  # `warning` and `critical`, critical past `critical`.
  rule =
    alert:
    {
      environment,
      severity,
      condition,
    }:
    let
      loki = (alert.source or "prometheus") == "loki";
      ranged = alert ? step;
    in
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
        pages = lib.boolToString ((alert.pages or false) && severity == "critical");
      };
      annotations = {
        summary = alert.title;
        # What fired, its likely cause and where in Grafana to confirm it,
        # for the rule's environment.
        description = alert.description environment;
        panel_url = ''{{ reReplaceAll "/$" "" externalURL }}${dash}?var-env=${environment}&viewPanel=${toString alert.panelId}'';
        __dashboardUid__ = uid;
        __panelId__ = toString alert.panelId;
      };
      data = [
        {
          refId = "A";
          datasourceUid = if loki then "loki" else "prometheus";
          relativeTimeRange = {
            from = alert.window;
            to = 0;
          };
          model = {
            refId = "A";
            expr = alert.expr environment;
            intervalMs = 1000;
            maxDataPoints = 43200;
          }
          // (
            if loki then
              {
                queryType = if ranged then "range" else "instant";
              }
              // lib.optionalAttrs ranged { inherit (alert) step; }
            else
              {
                instant = !ranged;
                range = ranged;
              }
              // lib.optionalAttrs ranged { interval = alert.step; }
          );
        }
        (expression "B" {
          type = "reduce";
          expression = "A";
          reducer = alert.reducer or "last";
        })
        (expression "C" {
          type = "math";
          expression = condition;
        })
      ];
    };

  # Prod: critical past `critical` (a warning instead with
  # `prodSeverity = "warning"`), and warning in the band below it when the
  # alert has `warning`. Dev: one warning past `devWarning` (default
  # `critical`), for alerts with `dev = true`. Past is `comparator`, `>`
  # unless the alert says `<`.
  rulesOf =
    alert:
    let
      num = builtins.toJSON;
      past = alert.comparator or ">";
      notPast = if past == ">" then "<=" else ">=";
    in
    [
      (rule alert {
        environment = "prod";
        severity = alert.prodSeverity or "critical";
        condition = "is_number($B) && $B ${past} ${num alert.critical}";
      })
    ]
    ++ lib.optional (alert ? warning) (
      rule alert {
        environment = "prod";
        severity = "warning";
        condition = "is_number($B) && $B ${past} ${num alert.warning} && $B ${notPast} ${num alert.critical}";
      }
    )
    ++ lib.optional (alert.dev or false) (
      rule alert {
        environment = "dev";
        severity = "warning";
        condition = "is_number($B) && $B ${past} ${num (alert.devWarning or alert.critical)}";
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

  # ---- Alert text ----
  #
  # Each description says what fired, its likely cause, and where in Grafana
  # to confirm it (a panel, the Logs or Traces dashboard, a query), so a
  # cause is confirmed without AWS access. The relay posts the first 300
  # characters to Macro Alerts: what and cause come first.
  #
  # A rule with no series (noDataState OK) still expands its annotations,
  # with no `$values.B`, and humanize/humanizePercentage fail on that nil
  # (Grafana logs a template expansion error and keeps the raw template), so
  # the value is printed only when there is one, as the cluster's rules do
  # (infra/k8s/observability/cluster/modules/grafana.nix `share`).
  valueB = fn: "{{ with $values.B }}{{ ${fn} .Value }}{{ end }}";
  pctB = valueB "humanizePercentage";
  numB = valueB "humanize";
  # Grafana paths in the rule's environment.
  panelAt = env: id: "${dash}?var-env=${env}&viewPanel=${toString id}";
  logsAt = env: extra: "/d/${c.uids.logs}?var-env=${env}${extra}";
  errorLogs = env: logsAt env "&var-level=error";
  tracesAt = env: "/d/${c.uids.traces}?var-env=${env}";
  # TraceQL for the service's spans in `env` (Explore, Tempo).
  traceql = env: extra: c.spans env extra;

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
      description =
        env:
        "{{ $labels.endpoint }}: ${pctB} of its answers in 10 minutes were the service's own failure (server_error, unavailable, temporarily_unavailable). Likely: something the endpoint needs is down (the database, KMS signing, the vault) or the last deploy broke it. Confirm: KMS and vault failures (${panelAt env 21}, ${panelAt env 30}), error lines in ${errorLogs env}, and error traces in ${tracesAt env} (TraceQL ${traceql env " && status=error"}); a Tasks started annotation just before the rise points at the deploy.";
    }
    {
      uid = "connector-proxy-upstream-5xx";
      title = "Connector proxy: vendor answering 5xx";
      panelId = 11;
      window = 900;
      expr = shareOver 900 "app" proxyRequests "" '',outcome="upstream_5xx"'' 10;
      warning = 0.05;
      critical = 0.2;
      description =
        env:
        "{{ $labels.app }}: ${pctB} of proxied requests in 15 minutes got a 5xx from the vendor. Likely: the vendor's outage, not the connector. Confirm: only this app rises on ${panelAt env 11} (one vendor, not every app) and the vendor's status page; the connector's own failures would show as server_error on ${panelAt env 5}.";
    }
    {
      # Datadog's connector-refresh-failures: failed over refreshes plus 10,
      # by provider, in 30 minutes. Datadog counted `connector.refresh`
      # spans; this counts `connector.refresh.attempts`, the vendor refreshes
      # alone. Its `error` is the span's `failed` less failures before the
      # vendor call (the lock, the database), and its total leaves out
      # refreshes that reused a newer credential or were deferred, so the
      # rate reads a little higher than Datadog's for the same failures.
      uid = "connector-refresh-failures";
      # Datadog fired on the first evaluation past the threshold.
      for = "0s";
      title = "Connector token refresh failure rate by provider";
      panelId = 16;
      window = 1800;
      expr = env: refreshFailureRate env "30m";
      warning = 0.1;
      critical = 0.2;
      description =
        env:
        "{{ $labels.app }}: ${pctB} of token refreshes failed in 30 minutes (not revoked: the vendor errored, timed out or answered something unreadable). Likely: the vendor is down or rate-limiting; a rotated or wrong client secret fails every refresh of the app. Confirm: the failing refresh traces in ${tracesAt env} (TraceQL ${traceql env " && name=\"connector.refresh\" && status=error"}) carry the vendor's answer; ${panelAt env 16} shows whether one app or all fail. Connections stop working once their access tokens expire.";
    }
    {
      uid = "connector-events-gave-up";
      title = "Connector gave up delivering security events";
      panelId = 18;
      window = 900;
      expr = env: sumIncrease env "15m" "" deliveries '',outcome="gave_up"'';
      critical = 0;
      dev = true;
      description =
        env:
        "${numB} security events (SETs) were dropped in 15 minutes after their last retry: a receiver never heard of a revocation or change. Likely: the receiver (Macro) was down or rejected them for longer than the retries. Confirm: the delivery traces in ${tracesAt env} (TraceQL ${traceql env " && name=\"connector.events.deliver_due\""}) and ${errorLogs env} name the receiver and its answer.";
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
      description =
        env:
        "At least ${numB} security events stayed undelivered for 15 minutes. Likely: the receiver is failing (deliveries retry) or the deliver_events round is failing (nothing is tried). Confirm: retry and gave_up on ${panelAt env 18} mean the receiver; no deliveries at all plus deliver_events on ${panelAt env 31} mean the round (usually the database).";
    }
    {
      uid = "connector-vault-failures";
      title = "Connector vault failures";
      panelId = 20;
      window = 600;
      expr = env: sumIncrease env "10m" "op" vaultFailures "";
      critical = 0;
      dev = true;
      description =
        env:
        "${numB} vault {{ $labels.op }} failures in 10 minutes: stored credentials can't be sealed or opened, so connects or calls fail. Likely: KMS (throttling, an outage, or a key policy or role change). Confirm: the KMS error lines on ${panelAt env 30} say which; ${errorLogs env}&var-search=sealed shows each.";
    }
    {
      uid = "connector-kms-failures";
      title = "Connector KMS signing failures";
      panelId = 21;
      window = 600;
      expr = env: sumIncrease env "10m" "" kmsFailures "";
      critical = 0;
      dev = true;
      description =
        env:
        "${numB} KMS signing failures in 10 minutes: the connector can't sign tokens, so OAuth answers fail. Likely: KMS throttling or an outage, or the task role lost kms:Sign on the key. Confirm: the failing spans' errors in ${tracesAt env} (TraceQL ${traceql env " && name=\"connector.signer.sign\" && status=error"}); AccessDenied means the role or key policy, throttling or 5xx means KMS.";
    }
    # ---- Ported from Connect's Datadog monitors ----
    {
      # trace.http.server.request errors/hits on the private API's
      # resources, here the span metrics' 5xx over requests on its
      # endpoints. Datadog's `errors` were error spans; a Rust server span is
      # ERROR on any `error!` inside it, so this counts the 5xx answers the
      # monitor describes.
      uid = "dd-connector-private-api-5xx";
      # Datadog fired on the first evaluation past the threshold.
      for = "0s";
      title = "Connector private API 5xx rate";
      panelId = 29;
      window = 600;
      expr = env: privateApi5xx env "10m";
      warning = 0.02;
      critical = 0.05;
      description =
        env:
        "${pctB} of private API requests (the agent harness and document storage) answered 5xx in 10 minutes. Likely: 503 `Unavailable` from KMS, the database or a vendor that is down, or the last deploy. Confirm: ${panelAt env 33} splits it by endpoint; error traces in ${tracesAt env} (TraceQL ${traceql env " && span.http.response.status_code >= 500"}) show which dependency failed; KMS on ${panelAt env 30}.";
    }
    {
      # Datadog's log-based metric over the same two lines, summed over 5
      # minutes.
      uid = "dd-connector-kms-errors";
      # Datadog fired on the first evaluation past the threshold.
      for = "0s";
      title = "Connector vault KMS errors";
      panelId = 30;
      source = "loki";
      window = 300;
      expr = env: "sum(count_over_time(${logs env} ${kmsLines} [5m]))";
      critical = 0;
      pages = true;
      description =
        env:
        "${numB} vault KMS failures in 5 minutes: a credential could not be sealed or opened. Likely: KMS throttling or an outage (calls fail with 503), or a refusal (key policy, role, encryption context; the connection reads as needing reauth). Expected while a grant cut runbook is in progress. Confirm: ${panelAt env 30} groups the lines by message; ${errorLogs env}&var-search=sealed shows each line's KMS error.";
    }
    {
      # Datadog: the job's failures summed per 2 minutes, the least of the
      # last 10 minutes above 0. Loki has no subqueries: a range query at a
      # 2-minute step over 10 minutes has a point only for a step with a
      # failure, so the rule counts the points and needs all 5.
      uid = "dd-connector-scheduler-failing";
      # Datadog fired on the first evaluation past the threshold.
      for = "0s";
      title = "Connector scheduled rounds failing";
      panelId = 31;
      source = "loki";
      window = 600;
      step = "2m";
      reducer = "count";
      expr = env: roundFailures env "2m";
      critical = 4;
      description =
        env:
        "Every {{ $labels.round_job }} round for 10 minutes returned an error, so that job is doing nothing (refresh_due: tokens expire unrefreshed; deliver_events: Macro misses connection changes). Likely: the database (unreachable, a rotated password, a failing query). Confirm: the failed rounds' `error` field in ${errorLogs env}&var-search=scheduled%20round%20failed, and db_check_failed or db_secret_unreadable lines next to them.";
    }
    {
      # Datadog read `connector.events.deliver_due`'s `failed` per minute,
      # the least of 5 minutes above 0. Here the deliveries that failed
      # (`retry` or `gave_up`) in the 2 minutes to each minute: a minute's
      # increase needs two samples of a counter exported every minute.
      uid = "dd-connector-events-failing";
      # Datadog fired on the first evaluation past the threshold.
      for = "0s";
      title = "Connector events delivery failing";
      panelId = 18;
      window = 600;
      expr =
        env: "min_over_time((${sumIncrease env "2m" "" deliveries '',outcome=~"retry|gave_up"''})[5m:1m])";
      critical = 0;
      description =
        env:
        "Event deliveries failed in every minute for 5 minutes (non-2xx, timeout or connection refused); they wait in the outbox and are retried, then given up (connector-events-gave-up). Likely: the receiver (Macro) is down or rejecting them. Confirm: the delivery traces in ${tracesAt env} (TraceQL ${traceql env " && name=\"connector.events.deliver_due\""}) and ${errorLogs env} show the receiver's answer.";
    }
    {
      # aws.ecs.service.running (CloudWatch, the connect account; Grafana's
      # `cloudwatch` datasource reads Macro's account only) becomes the
      # tasks whose sidecar sent task metrics in the last 2 minutes, the most
      # in 10 minutes. It has a point only while some task reports, so a
      # telemetry gap (every sidecar gone, as when a deploy dropped the
      # sidecar from the task definition while ECS ran 2 of 2) is not paged
      # as an outage: connector-no-data reports it, without paging.
      uid = "dd-connector-task-count";
      # Datadog fired on the first evaluation past the threshold.
      for = "0s";
      title = "Connector running tasks";
      panelId = 28;
      window = 600;
      comparator = "<";
      expr = env: "max_over_time(${runningTasks env}[10m:1m])";
      critical = 2;
      pages = true;
      description =
        env:
        "Only ${numB} connector task(s) reported for 10 minutes while the service still sends telemetry: one task left serves everything with no spare. Likely: a task crash-looping or failing its health check, often after a deploy. Confirm: ${panelAt env 28} (running and started tasks; a Tasks started annotation marks the deploy) and the stopped task's last lines in ${errorLogs env}. If its sidecar alone is broken the task may run; no telemetry at all is connector-no-data.";
    }
    {
      uid = "connector-no-data";
      title = "No telemetry from the connector (tasks may be fine)";
      panelId = 28;
      window = 600;
      # 1 when the connector sent metrics in the last week but none in 10
      # minutes; nothing otherwise, so it stays quiet before its first data
      # and once it has been gone a week. `connector.events.pending` is
      # reported every export by every task, traffic or not. A warning, not
      # paged: every connector signal (metrics, logs, traces) rides the
      # sidecar, so this can't tell a down service from lost telemetry.
      expr =
        env:
        "vector(1) unless on () count(last_over_time(${pending}${sel env ""}[10m])) and on () count(last_over_time(${pending}${sel env ""}[7d]))";
      critical = 0;
      prodSeverity = "warning";
      dev = true;
      description =
        env:
        "Telemetry missing: connector-service sent no metrics, logs or traces for 10 minutes; its tasks may be running fine. Likely: the running task definition lost its Alloy sidecar or its OTLP export config (a deploy from a stale branch), or the PrivateLink path to Grafana broke (endpoint, private ingest NLB, bearer token). Confirm: the Telemetry gap annotation on ${panelAt env 28} marks when it stopped; tasks started by a deploy without the sidecar never show, so a gap that starts at a Connect deploy, with no Tasks started mark, means the task definition (check its containers); a gap with no deploy means the ingest path.";
    }
  ];
in
{
  inherit dashboard;

  # `/d/connector`: the same dashboard under its first uid, out of the
  # Connect links (no `connect` tag).
  legacy = dashboard // {
    uid = "connector";
    title = "Connect / Metrics (old link)";
    tags = [
      "macro"
      "connector"
    ];
    description = "The old address of Connect / Metrics (/d/connect-metrics), kept so links already sent still open. Use Connect / Metrics.";
  };

  group = {
    orgId = 1;
    name = "Connector";
    folder = "Macro";
    interval = "1m";
    rules =
      let
        rules = lib.concatMap rulesOf alerts;
        # Bare `$values.B.Value` fails to expand while a rule has no series
        # (see valueB above).
        bare = lib.filter (r: lib.hasInfix "$values.B.Value" r.annotations.description) rules;
      in
      assert lib.assertMsg (bare == [ ])
        "connector.nix: use valueB, not a bare $values.B.Value, in ${
          lib.concatMapStringsSep ", " (r: r.uid) bare
        }";
      rules;
  };
}
