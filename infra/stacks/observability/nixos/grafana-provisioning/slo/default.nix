# SLOs from objectives.nix: the SLI queries, the multi-window multi-burn-rate
# alert rules, and the queries the dashboards share.
#
# Burn rate is the error ratio over a window divided by the budget
# (1 - objective): at 1 the budget lasts exactly `windowDays`. The windows
# come in pairs, from the Google SRE workbook; a pair burns while both its
# long window (enough errors to matter) and its short one (still happening)
# burn faster than its factor. One rule per service, objective and tier
# fires while either of the tier's pairs burns:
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

  # ---- Load balancer (Mimir) ------------------------------------------------

  # The same counts as albCounts, copied into Mimir by the cluster's
  # cloudwatch-metrics Alloy (infra/k8s/observability/cluster/modules/
  # cloudwatch-metrics), which reads this. One sample per target group and
  # `bucket` seconds, at the bucket's start, holding that bucket's count: sum
  # them with sum_over_time, never rate or increase. Labels: `service`,
  # `target_group`, `load_balancer`, `job` (the same from the Alloy and
  # the backfill, so both write one series), and `le` (the bound, as written
  # in objectives.nix) on `within`. Mimir keeps 30 days.
  albMetrics = {
    bucket = 300;
    job = "cloudwatch-alb";
    series = {
      requests = {
        name = "alb_target_requests";
        metricName = "RequestCount";
        statistic = "Sum";
      };
      errors = {
        name = "alb_target_5xx";
        metricName = "HTTPCode_Target_5XX_Count";
        statistic = "Sum";
      };
      responses = {
        name = "alb_target_responses";
        metricName = "TargetResponseTime";
        statistic = "SampleCount";
      };
      # Responses within `le` seconds: `TC(:<le>)`, one statistic per bound.
      within = {
        name = "alb_target_responses_within";
        metricName = "TargetResponseTime";
      };
    };
    withinStatistic = seconds: "TC(:${secondsText seconds})";
    # Every bound some service's latency objective uses.
    bounds = lib.unique (map (service: service.latency.seconds) objectives.services);
  };

  # An SLI's two sums over `range` (a PromQL duration or a Grafana variable)
  # from albMetrics: `bad` (availability) or `good` (latency), and `total`.
  # No 5xx (or no fast response) in the range is no series, so zero.
  #
  # Only the service's configured target group, as CloudWatch was asked, and
  # only what the Alloy and the backfill wrote (`job`): after a move, the old
  # pair's samples stay in Mimir but out of the sums. Offset
  # by one bucket, because a sample sits at its bucket's start: at time t the
  # range holds the buckets that start in (t - range - 5m, t - 5m], the
  # requests from t - range to t, as CloudWatch counts them.
  albSums =
    service: kind: range:
    let
      pair = ''service="${service.service}",target_group="${service.alb.targetGroup}",load_balancer="${service.alb.loadBalancer}",job="${albMetrics.job}"'';
      sum =
        series: extra:
        "sum(sum_over_time(${
          albMetrics.series.${series}.name
        }{${pair}${extra}}[${range}] offset ${toString albMetrics.bucket}s))";
    in
    if kind == "availability" then
      {
        bad = "(${sum "errors" ""} or vector(0))";
        total = sum "requests" "";
      }
    else
      {
        good = "(${sum "within" '',le="${secondsText service.latency.seconds}"''} or vector(0))";
        total = sum "responses" "";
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
      latency = spanLatency {
        selector = sel "";
        inherit range;
        inherit (service.latency) seconds;
      };
    in
    # No spans (or no 5xx) is no series; count it as zero, as a rule whose
    # query has no data is NoData as a whole, however its other windows burn.
    if kind == "availability" then
      {
        bad = "sum(increase(traces_spanmetrics_calls_total{${sel '',http_response_status_code=~"5.."''}}[${range}])) or vector(0)";
        total = "sum(increase(traces_spanmetrics_calls_total{${sel ""}}[${range}])) or vector(0)";
      }
    else
      {
        # Spans over the bound: the count minus those within it.
        bad = "(${latency.total} or vector(0)) - (${latency.good} or vector(0))";
        total = "${latency.total} or vector(0)";
      };
  # Server spans within `seconds` (`good`) and in all (`total`), from the
  # native latency histogram `traces_spanmetrics_latency`, or from the classic
  # `_bucket` and `_count` series where there is no native one. `by` is a
  # grouping such as "by (service) ".
  spanLatency =
    {
      selector,
      range,
      seconds,
      by ? "",
    }:
    let
      native = "sum ${by}(increase(traces_spanmetrics_latency{${selector}}[${range}]))";
      classic =
        suffix: extra:
        "sum ${by}(increase(traces_spanmetrics_latency_${suffix}{${selector}${extra}}[${range}]))";
      bound = secondsText seconds;
    in
    {
      total = "(histogram_count(${native}) or ${classic "count" ""})";
      good = "(histogram_fraction(0, ${bound}, ${native}) * histogram_count(${native}) or ${classic "bucket" '',le="${bound}"''})";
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

  # CloudWatch publishes a load balancer's minute a minute or two late, so
  # its windows end this long ago: a window ending now would miss the newest
  # errors, and the next evaluation's short window would have moved past them.
  albLag = 180;

  # A window's name in refIds: "w1h", "w5m".
  ref = window: "w${duration window}";

  # A window's inputs, reduced to one number each: `<count>_<ref>` (count:
  # bad, good, total).
  windowData =
    service: kind: window:
    let
      source = sourceOf service;
      which = ref window;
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
              from = window + albLag;
              to = albLag;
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

  # The burn rate over one window (refId `<ref>`), from its reduced inputs.
  burn =
    service: kind: window:
    let
      which = ref window;
      bad =
        if kind == "latency" && sourceOf service == "alb" then
          "($total_${which} - $good_${which})"
        else
          "$bad_${which}";
    in
    expression which {
      type = "math";
      expression = "${bad} / $total_${which} / ${budgetOf service kind}";
    };

  # Fewer requests than this over a pair's long window can't burn: a handful
  # of errors at night would.
  minRequests = 100;

  pairsOf = tierName: builtins.filter (pair: pair.tier == tierName) pairs;
  windowsOf =
    tierName:
    lib.unique (
      lib.concatMap (pair: [
        pair.long
        pair.short
      ]) (pairsOf tierName)
    );

  # One pair burning: both windows over its factor.
  burning =
    pair:
    let
      long = "$" + ref pair.long;
      short = "$" + ref pair.short;
      factor = builtins.toJSON pair.factor;
    in
    "(is_number(${long}) && is_number(${short}) && $total_${ref pair.long} >= ${toString minRequests} && ${long} > ${factor} && ${short} > ${factor})";

  # What a pair means, for the description.
  pairText =
    pair:
    "above ${builtins.toJSON pair.factor} over both ${duration pair.long} and ${duration pair.short} (the budget gone in ${
      toString (lib.max 1 (builtins.floor (windowDays * 24 / pair.factor)))
    } hours)";

  uid =
    service: kind: tierName:
    "slo-${
      builtins.substring 0 12 (builtins.hashString "sha256" "${service.service}/${kind}/${tierName}")
    }";
  uidsOf = service: lib.concatMap (kind: map (uid service kind) (builtins.attrNames tiers)) kinds;

  # One rule per service, objective and tier, firing while either of the
  # tier's pairs burns: one alert, so one notification, however many burn.
  rule =
    service: kind: tierName:
    let
      tier = tiers.${tierName};
      tierPairs = pairsOf tierName;
      windows = windowsOf tierName;
      value = window: ''{{ printf "%.1f" $values.${ref window}.Value }} over ${duration window}'';
    in
    {
      uid = uid service kind tierName;
      title = "[SLO] ${service.title} ${kind}: ${tierName} burn";
      condition = "C";
      for = "0s";
      # No requests in a window: nothing burns.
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
        burn = tierName;
        sli_source = sourceOf service;
      };
      annotations = {
        summary = "${service.title} is spending its ${kind} budget too fast. Burn rate: ${
          lib.concatMapStringsSep ", " value windows
        }";
        description = "Objective: ${describe service kind} over ${toString windowDays} days. Fires while the burn rate is ${
          lib.concatMapStringsSep ", or " pairText tierPairs
        }. Source: ${
          if sourceOf service == "alb" then "the prod load balancer" else "prod server spans"
        }. Shadow: notifies, never pages.";
        runbook_url = runbookUrl;
        dashboard_url = ''{{ reReplaceAll "/$" "" externalURL }}/d/${dashboardUid}'';
        apm_url = ''{{ reReplaceAll "/$" "" externalURL }}/d/apm-service?var-env=prod&var-service=${service.service}'';
      };
      data =
        lib.concatMap (windowData service kind) windows
        ++ map (burn service kind) windows
        ++ [
          (expression "C" {
            type = "math";
            expression = lib.concatMapStringsSep " || " burning tierPairs;
          })
        ];
    };

  allGroups = lib.mapAttrsToList (tierName: tier: {
    orgId = 1;
    name = "SLO ${tierName} burn";
    folder = "SLOs";
    inherit (tier) interval;
    rules = lib.concatMap (service: map (kind: rule service kind tierName) kinds) objectives.services;
  }) tiers;
  allRules = lib.concatMap (group: group.rules) allGroups;

  # objectives.alertRules = false deletes them, and a service in
  # objectives.retired loses its own: Grafana keeps a provisioned rule whose
  # file is gone, so removing the rules (or reverting them) is not enough.
  enabled =
    let
      live = map (service: service.service) objectives.services;
      both = lib.intersectLists live objectives.retired;
    in
    lib.throwIf (both != [ ])
      "slo/objectives.nix: ${lib.concatStringsSep ", " both} is in both services and retired; take it out of retired"
      objectives.alertRules;
  groups = if enabled then allGroups else [ ];
  deleteRules =
    map
      (uid: {
        orgId = 1;
        inherit uid;
      })
      (
        lib.optionals (!enabled) (map (rule: rule.uid) allRules)
        ++ lib.concatMap (service: uidsOf { inherit service; }) objectives.retired
      );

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

    Rules: ${toString (lib.length allRules)}, one per service, objective and
    tier${lib.optionalString (!enabled) " (turned off: `alertRules = false`)"}.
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
    albMetrics
    albSums
    spanCounts
    spanLatency
    groups
    deleteRules
    table
    ;
}
