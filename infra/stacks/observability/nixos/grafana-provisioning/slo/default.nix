# SLOs from objectives.nix: the SLI queries, the multi-window multi-burn-rate
# alert rules, and the queries the dashboards share.
#
# Burn rate is the error ratio over a window divided by the budget
# (1 - objective): at 1 the budget lasts exactly `windowDays`. Each rule is
# one pair of windows from the Google SRE workbook; it fires while both the
# long window (enough errors to matter) and the short one (still happening)
# burn faster than the factor:
#
#   1 h and 5 min above 14.4 (2 % of the budget in an hour)    fast, critical
#   6 h and 30 min above 6   (5 % in six hours)                fast, critical
#   1 d and 2 h above 3      (10 % in a day)                   slow, warning
#   3 d and 6 h above 1      (10 % in three days)              slow, warning
#
# The rules are in shadow: `shadow = "slo"`, `pages = "false"`, so they post
# to GoAlert's Notify service and never page, whatever their severity.
{ lib }:
let
  objectives = import ./objectives.nix;
  inherit (objectives) windowDays;

  dashboardUid = "slo";
  runbookUrl = "https://github.com/macro-inc/macro/blob/main/docs/runbooks/slo.md";

  pairs = [
    {
      name = "1h";
      long = 3600;
      short = 300;
      factor = 14.4;
      tier = "fast";
    }
    {
      name = "6h";
      long = 21600;
      short = 1800;
      factor = 6;
      tier = "fast";
    }
    {
      name = "1d";
      long = 86400;
      short = 7200;
      factor = 3;
      tier = "slow";
    }
    {
      name = "3d";
      long = 259200;
      short = 21600;
      factor = 1;
      tier = "slow";
    }
  ];
  tiers = {
    fast = {
      severity = "critical";
      # Every 5 minutes, the shortest window.
      interval = "5m";
    };
    slow = {
      severity = "warning";
      interval = "30m";
    };
  };

  # A window in seconds as a PromQL duration and as text.
  duration =
    seconds:
    if lib.mod seconds 86400 == 0 then
      "${toString (seconds / 86400)}d"
    else if lib.mod seconds 3600 == 0 then
      "${toString (seconds / 3600)}h"
    else
      "${toString (seconds / 60)}m";

  kinds = [
    "availability"
    "latency"
  ];
  # A number as written: 99.5 → "99.5", 1.024 → "1.024", 99 → "99". Also
  # the span histogram's `le` label and CloudWatch's `TC(:seconds)`.
  number =
    value:
    let
      trim =
        text:
        if lib.hasSuffix "0" text && lib.hasInfix "." text then
          trim (lib.removeSuffix "0" text)
        else
          lib.removeSuffix "." text;
    in
    if builtins.isInt value then toString value else trim (lib.strings.floatToString value);
  secondsText = number;
  # The objective in percent, as a fraction, and its budget.
  percentOf =
    service: kind: if kind == "availability" then service.availability else service.latency.percent;
  objectiveOf = service: kind: percentOf service kind / 100.0;
  # The budget as written, rounded to whole millionths: 100 - 99.9 is
  # 0.0999… in floating point.
  budgetOf =
    service: kind:
    number ((1000000 - builtins.floor (percentOf service kind * 10000 + 0.5)) / 1000000.0);
  describe =
    service: kind:
    if kind == "availability" then
      "${number service.availability} % of requests without a 5xx"
    else
      "${number service.latency.percent} % of requests within ${secondsText service.latency.seconds} s";
  sourceOf = service: service.alertSource or objectives.alertSource;

  # ---- Load balancer (CloudWatch) -------------------------------------------

  # Fine enough for the window, coarse enough to stay cheap.
  albPeriod =
    window:
    if window <= 1800 then
      60
    else if window <= 21600 then
      300
    else
      3600;
  albMetric =
    service:
    {
      metricName,
      statistic,
      period,
    }:
    {
      namespace = "AWS/ApplicationELB";
      inherit metricName statistic;
      dimensions = {
        LoadBalancer = [ service.alb.loadBalancer ];
        TargetGroup = [ service.alb.targetGroup ];
      };
      region = "us-east-1";
      period = toString period;
      matchExact = true;
      metricQueryType = 0;
      metricEditorMode = 0;
      queryMode = "Metrics";
      # The same label on every query, so math joins them on the dimensions.
      label = "value";
    };
  # The two counts of an SLI, `bad` and `total`, as CloudWatch metrics.
  albCounts = service: kind: period: {
    total = albMetric service {
      metricName = if kind == "availability" then "RequestCount" else "TargetResponseTime";
      statistic = if kind == "availability" then "Sum" else "SampleCount";
      inherit period;
    };
    # Latency counts the good ones (`TC(:seconds)`, requests answered within
    # `seconds`); bad = total - good.
    good = lib.optionalAttrs (kind == "latency") (
      albMetric service {
        metricName = "TargetResponseTime";
        statistic = "TC(:${secondsText service.latency.seconds})";
        inherit period;
      }
    );
    bad = lib.optionalAttrs (kind == "availability") (
      albMetric service {
        metricName = "HTTPCode_Target_5XX_Count";
        statistic = "Sum";
        inherit period;
      }
    );
  };

  # ---- Spans (Mimir) ----------------------------------------------------------

  # Server spans of HTTP requests: those with a status code.
  spanSelector =
    service: env: extra:
    ''service="${service.service}",deployment_environment="${env}",span_kind="SPAN_KIND_SERVER",http_response_status_code!=""${extra}'';
  # `bad` and `total` over `range` (a PromQL duration, or a Grafana variable
  # such as $__range).
  spanCounts =
    service: kind: env: range:
    let
      sel = spanSelector service env;
    in
    if kind == "availability" then
      {
        # No 5xx at all is no series; count it as zero.
        bad = "sum(increase(traces_spanmetrics_calls_total{${sel '',http_response_status_code=~"5.."''}}[${range}])) or vector(0)";
        total = "sum(increase(traces_spanmetrics_calls_total{${sel ""}}[${range}]))";
      }
    else
      {
        # Spans over the bound: the count minus the bucket at the bound.
        bad = "sum(increase(traces_spanmetrics_latency_count{${sel ""}}[${range}])) - sum(increase(traces_spanmetrics_latency_bucket{${sel '',le="${secondsText service.latency.seconds}"''}}[${range}]))";
        total = "sum(increase(traces_spanmetrics_latency_count{${sel ""}}[${range}]))";
      };

  # ---- Alert rules -----------------------------------------------------------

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
  reduce =
    refId: input:
    expression refId {
      type = "reduce";
      expression = input;
      reducer = "sum";
    };

  # A window's inputs, reduced to one number each: `<count>_<which>` (count:
  # bad, good, total; which: long, short).
  windowData =
    service: kind: which: window:
    let
      source = sourceOf service;
      counts =
        if source == "alb" then
          lib.filterAttrs (_: query: query != { }) (albCounts service kind (albPeriod window))
        else
          spanCounts service kind "prod" (duration window);
      query =
        count: model:
        let
          refId = "${count}_${which}_query";
        in
        if source == "alb" then
          {
            inherit refId;
            datasourceUid = "cloudwatch";
            relativeTimeRange = {
              from = window;
              to = 0;
            };
            model = model // {
              inherit refId;
              # CloudWatch's query id: unique in the request.
              id = "${count}_${which}";
            };
          }
        else
          {
            inherit refId;
            datasourceUid = "prometheus";
            relativeTimeRange = {
              from = 600;
              to = 0;
            };
            model = {
              inherit refId;
              expr = model;
              instant = true;
              range = false;
              intervalMs = 1000;
              maxDataPoints = 43200;
            };
          };
    in
    lib.mapAttrsToList query counts
    ++ lib.mapAttrsToList (count: _: reduce "${count}_${which}" "${count}_${which}_query") counts;

  # The burn rate over one window, from its reduced inputs.
  burn =
    service: kind: which:
    let
      bad =
        if kind == "latency" && sourceOf service == "alb" then
          "($total_${which} - $good_${which})"
        else
          "$bad_${which}";
    in
    "${bad} / $total_${which} / ${budgetOf service kind}";

  # Fewer requests than this over the long window can't burn: a handful of
  # errors at night would.
  minRequests = 100;

  uid =
    service: kind: pair:
    "slo-${
      builtins.substring 0 12 (builtins.hashString "sha256" "${service.service}/${kind}/${pair.name}")
    }";

  rule =
    service: kind: pair:
    let
      tier = tiers.${pair.tier};
      long = duration pair.long;
      short = duration pair.short;
      factor = builtins.toJSON pair.factor;
    in
    {
      uid = uid service kind pair;
      title = "[SLO] ${service.title} ${kind}: ${pair.tier} burn (${long} and ${short})";
      condition = "C";
      for = "0s";
      # No requests (or no 5xx at all) in a window: nothing burns.
      noDataState = "OK";
      # Shadow: a rule that can't run says nothing; its health shows in Grafana.
      execErrState = "KeepLast";
      isPaused = false;
      labels = {
        shadow = "slo";
        slo = kind;
        inherit (service) service;
        environment = "prod";
        inherit (tier) severity;
        pages = "false";
        burn_window = long;
        sli_source = sourceOf service;
      };
      annotations = {
        summary = "${service.title} is spending its ${kind} budget ${"{{ printf \"%.1f\" $values.long.Value }}"} times too fast (${long}), ${"{{ printf \"%.1f\" $values.short.Value }}"} (${short})";
        description = "Objective: ${describe service kind} over ${toString windowDays} days. Fires while the burn rate is above ${factor} over both ${long} and ${short}: at that rate the budget lasts ${
          toString (lib.max 1 (builtins.floor (windowDays * 24 / pair.factor)))
        } hours. Source: ${
          if sourceOf service == "alb" then "the prod load balancer" else "prod server spans"
        }. Shadow: notifies, never pages.";
        runbook_url = runbookUrl;
        dashboard_url = ''{{ reReplaceAll "/$" "" externalURL }}/d/${dashboardUid}'';
        apm_url = ''{{ reReplaceAll "/$" "" externalURL }}/d/apm-service?var-env=prod&var-service=${service.service}'';
      };
      data =
        windowData service kind "long" pair.long
        ++ windowData service kind "short" pair.short
        ++ [
          (expression "long" {
            type = "math";
            expression = burn service kind "long";
          })
          (expression "short" {
            type = "math";
            expression = burn service kind "short";
          })
          (expression "C" {
            type = "math";
            expression = "is_number($long) && is_number($short) && $total_long >= ${toString minRequests} && $long > ${factor} && $short > ${factor}";
          })
        ];
    };

  groups = lib.mapAttrsToList (tierName: tier: {
    orgId = 1;
    name = "SLO ${tierName} burn";
    folder = "SLOs";
    inherit (tier) interval;
    rules = lib.concatMap (
      service:
      lib.concatMap (kind: map (rule service kind) (builtins.filter (p: p.tier == tierName) pairs)) kinds
    ) objectives.services;
  }) tiers;

  # ---- SLO.md ---------------------------------------------------------------

  table = ''
    # Service level objectives

    Generated from `objectives.nix` by `nix run .#render` in
    `infra/k8s/observability/cluster`; change the objectives there. Over a
    rolling ${toString windowDays} days. Alert rules (`SLOs` folder in
    Grafana) read the source in the last column; they are in shadow: they
    notify GoAlert's Notify service and never page. Burn-rate windows and
    what to do when one fires: [the runbook](../../../../../../docs/runbooks/slo.md).

    | Service | Availability | Latency | Alerts read | Proposed from (28 days to 2026-11-30, load balancer) |
    | --- | --- | --- | --- | --- |
    ${lib.concatMapStringsSep "\n" (
      s:
      "| `${s.service}` | ${number s.availability} % | ${number s.latency.percent} % within ${secondsText s.latency.seconds} s | ${
        if sourceOf s == "alb" then "load balancer" else "spans"
      } | ${s.measured} |"
    ) objectives.services}

    Left out:

    ${lib.concatStringsSep "\n" (lib.mapAttrsToList (k: v: "- `${k}`: ${v}") objectives.excluded)}

    Rules: ${
      toString (lib.length (lib.concatMap (g: g.rules) groups))
    }, ${toString (builtins.length kinds)} per service and burn-rate pair.
  '';
in
{
  inherit
    objectives
    windowDays
    dashboardUid
    runbookUrl
    pairs
    duration
    budgetOf
    objectiveOf
    percentOf
    number
    describe
    secondsText
    sourceOf
    albCounts
    albPeriod
    spanCounts
    groups
    table
    ;
}
