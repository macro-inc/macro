# Datadog's monitors (infra/stacks/monitoring/monitors/) as Grafana alert
# rules, in shadow: each rule evaluates beside its Datadog monitor, carries
# `shadow = "datadog"`, and notifies GoAlert's `Notify` service without ever
# paging (alerting.nix routes it), until it has fired when Datadog did. A
# monitor that sends nothing in Datadog (`route = "silent"`) sends nothing here,
# and neither does one whose Datadog monitor is shown to post the same alerts
# (`duplicateDelivery = true`, labelled `duplicate_delivery = "datadog"`): it
# keeps evaluating for the comparison while Datadog's notification stands.
#
# One file per Datadog source file, listing each of its monitors:
#
# - Ported: `inputs` (each a query and the reducer that makes it one value per
#   series), the `value` computed from them, and Datadog's `comparator`,
#   `critical` and optional `warning`, `window` (the range the inputs read) and
#   `delay` (Datadog's evaluation delay). An input can read its own `window`,
#   ending `endsBefore` seconds earlier (an anomaly band's history, a
#   forecast's starting point). `translation` says what differs from Datadog's
#   query, `comparison` what running beside it has shown so far. A monitor split
#   into several rules (per region, per instance) has an entry per `part`. Its
#   rules evaluate every `interval`, the file's unless the monitor sets one; a
#   monitor with its own interval goes in a group of its own. `tagLabels` maps
#   a tag in Datadog's name (`{{tablename.name}}`) to the series label that
#   holds it. `noData = "KeepLast"` keeps a rule's state while its data is
#   missing, as Datadog's `onMissingData: 'default'` does on an avg, min or max
#   window (a sum window reads no data as zero), and keeps a missing series'
#   state for a day of evaluations; there an input reduced by `sum` or `count`
#   that has no points also leaves the value with none. `recovery` is
#   Datadog's recovery window: a second value, which must also be back past
#   `critical` before a firing rule resolves. `known` is 1 when Datadog would
#   judge the window and 0 when it would skip it (its `requireFullWindow`):
#   while it is 0 the rule keeps its state. `resolve` holds Datadog's recovery
#   thresholds (`criticalRecovery`, `warningRecovery`) per severity: a firing
#   rule resolves only once the value is no longer past its severity's.
# - Already a Grafana rule: `status = "in-grafana"`, the `grafanaRules` uids
#   and the `reason` (where the rule lives and how it differs).
# - Not ported: `status = "not-ported"` and the `reason`.
#
# MAPPING.md, rendered by the observability cluster's flake, lists them all.
{ lib }:
let
  # Query constructors: the datasource, the query model Grafana stores, and
  # the query as MAPPING.md prints it.
  q = {
    loki = expr: {
      datasourceUid = "loki";
      model = {
        inherit expr;
        queryType = "instant";
        intervalMs = 1000;
        maxDataPoints = 43200;
      };
      text = "Loki: `${expr}`";
    };
    # Datadog's quoted phrases (`"<phrase>"`, any of them) as the body of a
    # LogQL line filter regex: case-insensitive whole words in sequence, with
    # any run of separators between them. Datadog's tokenizer keeps a lone
    # dot inside a word between two letters or two digits (`stripe.audit`,
    # `192.168.1.1`) and splits a word at any other (`5.stripe` is `5` and
    # `stripe`). This approximates the tokenizer for the separators the
    # phrases and their log lines have; it isn't the tokenizer.
    words =
      phrases:
      let
        word = "a-z0-9_";
        # The characters a lone dot joins to a neighbour of the same kind.
        kind =
          char:
          if builtins.match "[A-Za-z]" char != null then
            "a-z"
          else if builtins.match "[0-9]" char != null then
            "0-9"
          else
            null;
        firstKind = text: kind (builtins.substring 0 1 text);
        lastKind = text: kind (builtins.substring (builtins.stringLength text - 1) 1 text);
        joins = left: right: lastKind left != null && lastKind left == firstKind right;
        # A run of word characters and dots as Datadog's words.
        wordsOf =
          run:
          (builtins.foldl'
            (
              acc: part:
              if builtins.isList part then
                acc // { dots = builtins.head part; }
              else if part == "" then
                acc
              else if acc.words != [ ] && acc.dots == "." && joins (lib.last acc.words) part then
                {
                  words = lib.init acc.words ++ [ "${lib.last acc.words}.${part}" ];
                  dots = null;
                }
              else
                {
                  words = acc.words ++ [ part ];
                  dots = null;
                }
            )
            {
              words = [ ];
              dots = null;
            }
            (builtins.split "(\\.+)" run)
          ).words;
        escape = builtins.replaceStrings [ "." ] [ ''\\.'' ];
        # The start of the line, a separator other than a dot, or a dot not
        # after a character of the word's first kind; the end likewise.
        before =
          edge: if edge == null then "(?:^|[^${word}])" else ''(?:^|[^${word}.]|(?:^|[^${edge}])\\.)'';
        after =
          edge: if edge == null then "(?:$|[^${word}])" else ''(?:$|[^${word}.]|\\.(?:$|[^${edge}]))'';
        # Separators between two words: any run, but a lone dot only where it
        # doesn't join them.
        between = left: right: if joins left right then "(?:[^${word}.]|[^${word}]{2,})" else "[^${word}]+";
        phrase =
          text:
          let
            words = builtins.concatMap wordsOf (
              builtins.filter (part: builtins.isString part && part != "") (builtins.split "[^A-Za-z0-9_.]+" text)
            );
            joined = lib.concatImapStringsSep "" (
              i: w: (if i == 1 then "" else between (builtins.elemAt words (i - 2)) w) + escape w
            ) words;
          in
          "${before (firstKind (builtins.head words))}${joined}${after (lastKind (lib.last words))}";
      in
      "(?i)(?:${builtins.concatStringsSep "|" (map phrase phrases)})";
    prometheus = expr: {
      datasourceUid = "prometheus";
      model = {
        inherit expr;
        instant = true;
        range = false;
        intervalMs = 1000;
        maxDataPoints = 43200;
      };
      text = "Mimir: `${expr}`";
    };
    # The events a cumulative counter recorded in the minute to each
    # evaluation, exactly, per series. It is the reading less the series'
    # last reading before the minute, up to an hour back, so a series that
    # resumes after a gap counts nothing for the gap. It is the whole reading
    # for a series without one before (a task's first events create it) or
    # one that went down in the minute, from the reading before or between
    # two samples: its task restarted from 0. The services export every
    # minute, so a minute usually has one reading per series; when it has
    # two (an export that drifts) and the task restarts between them, the
    # events in the reading before the fall are lost, as are those between
    # the last reading and the restart. A restart goes
    # unseen when the first reading after it is already above the last one
    # before. Not `increase()`, which extrapolates to its range and drops the
    # events up to a series' first reading. `restarts`
    # lists the counters whose fall means the series restarted, and
    # `ignoring` the labels that tell them apart (a histogram's buckets and
    # count restart together).
    counterMinute =
      {
        selector,
        restarts ? [ selector ],
        ignoring ? [ ],
      }:
      let
        before = counter: "last_over_time(${counter}[1h] offset 1m)";
        fell = counter: "(min_over_time(${counter}[1m]) < ${before counter}) or resets(${counter}[1m]) > 0";
        restarted = builtins.concatStringsSep " or " (map fell restarts);
      in
      # `+ 0` drops the metric name, so every minute has the same series.
      "(((${selector} + 0) - ${before selector} unless ignoring (${builtins.concatStringsSep ", " ignoring}) (${restarted})) or (${selector} + 0))";
    # A metric by its dimensions: several values for one dimension give a
    # series per value, labelled with it.
    cloudwatch =
      {
        namespace,
        metricName,
        dimensions ? { },
        statistic,
        region ? "us-east-1",
      }:
      {
        datasourceUid = "cloudwatch";
        model = {
          inherit
            namespace
            metricName
            dimensions
            statistic
            region
            ;
          period = "60";
          matchExact = true;
          metricQueryType = 0;
          metricEditorMode = 0;
          queryMode = "Metrics";
          # Grafana names each series by its label and labels it with the
          # dimensions: the same label in every input lets math join series on
          # their dimensions alone.
          label = "value";
        };
        text =
          let
            dims = lib.concatStringsSep ", " (
              lib.mapAttrsToList (name: values: "${name}=${lib.concatStringsSep "|" values}") dimensions
            );
          in
          "CloudWatch ${region}: `${namespace} ${metricName} {${dims}} ${statistic}` per minute";
      };
    # A metric math expression (SEARCH and friends). Series are labelled
    # `Series` only, by the name CloudWatch gives them, or by `label`: a
    # dynamic label such as `${PROP('Dim.TableName')}` (`''${` in a Nix
    # string) names each series by a dimension.
    cloudwatchMath =
      {
        expression,
        region ? "us-east-1",
        label ? null,
      }:
      {
        datasourceUid = "cloudwatch";
        model = {
          inherit expression region;
        }
        // lib.optionalAttrs (label != null) { inherit label; }
        // {
          # Unused by an expression, but Grafana refuses a query without one.
          statistic = "Average";
          period = "60";
          metricQueryType = 0;
          metricEditorMode = 1;
          queryMode = "Metrics";
        };
        text = "CloudWatch ${region}: `${expression}`";
      };
    # A Metrics Insights query; series are labelled `Series` by their GROUP BY
    # value.
    metricsInsights =
      {
        sql,
        region ? "us-east-1",
      }:
      {
        datasourceUid = "cloudwatch";
        model = {
          sqlExpression = sql;
          # Unused by Metrics Insights, but Grafana refuses a query without one.
          statistic = "Average";
          inherit region;
          period = "60";
          metricQueryType = 1;
          metricEditorMode = 1;
          queryMode = "Metrics";
        };
        text = "CloudWatch Metrics Insights ${region}: `${sql}`";
      };
  };

  # Datadog's `forecast(…, 'linear', 1, interval='60m', history='1w')` read
  # `hours` ahead: the least-squares line through a week of hourly points
  # (`expression` gives them, a series per `label`), taken at its highest
  # (`toward = "up"`, for `max(next_…)`) or lowest point between now and then,
  # and moved toward the threshold by the points' standard deviation around
  # the line, the edge of Datadog's one-deviation band. FILL(…, LINEAR) gives
  # a missing hour the value between its neighbours, so the points stay an
  # hour apart. For points x₁…xₙ, CloudWatch's RUNNING_SUM averages to
  # Σ(n−i+1)·xᵢ / n, which with their mean and count gives the slope per hour,
  # (6(n+1)·mean − 12·running) / ((n+1)(n−1)); the deviation around the line
  # is the points' variance less slope²·(n²−1)/12.
  linearForecast =
    {
      expression,
      label,
      hours,
      toward,
    }:
    let
      filled = "FILL(${expression}, LINEAR)";
      points = q.cloudwatchMath {
        expression = filled;
        inherit label;
      };
      slope = "(6 * ($points + 1) * $mean - 12 * $running) / (($points + 1) * ($points - 1))";
      # abs() keeps rounding on a perfectly straight week from going negative.
      deviation = "abs($square - $mean * $mean - ${slope} * ${slope} * ($points * $points - 1) / 12) ** 0.5";
    in
    {
      inputs = [
        {
          id = "points";
          reducer = "count";
          query = points;
        }
        {
          id = "mean";
          reducer = "mean";
          query = points;
        }
        {
          id = "running";
          reducer = "mean";
          query = q.cloudwatchMath {
            expression = "RUNNING_SUM(${filled})";
            inherit label;
          };
        }
        {
          id = "square";
          reducer = "mean";
          query = q.cloudwatchMath {
            expression = "${filled}^2";
            inherit label;
          };
        }
        {
          # LINEAR fills only between points; REPEAT also fills after the
          # newest point, up to the range's last whole hour (neither fills
          # before the oldest), so the difference is how many hours old the
          # newest point is, to the hour.
          id = "repeated";
          reducer = "count";
          query = q.cloudwatchMath {
            expression = "FILL(${expression}, REPEAT)";
            inherit label;
          };
        }
      ];
      # The line now (the week's mean sits (n−1)/2 hours before the newest
      # point, which is `$repeated - $points` hours old), moved `hours` along
      # it if it heads `toward` the threshold, then a deviation further that
      # way.
      value =
        let
          now = "($points - 1) / 2 + $repeated - $points";
        in
        if toward == "up" then
          "$mean + ${slope} * (${now} + ${toString hours} * (${slope} > 0)) + ${deviation}"
        else
          "$mean + ${slope} * (${now} + ${toString hours} * (${slope} < 0)) - ${deviation}";
      window = 604800;
      # Datadog keeps a forecast's last state when its data stops, and a line
      # needs two points.
      noData = "KeepLast";
      known = "$points >= 2";
    };

  # Why a rule on a Rust service's own OpenTelemetry metrics has no data yet.
  appMetrics = "ECS services export their OpenTelemetry metrics only to the task's Datadog agent today (`init_otel_metrics` in `crates/platform/macro_entrypoint`), so no dev or prod series reach the cluster until they send them to the task's telemetry sidecar too; Mimir has them from local stacks only.";

  files =
    map
      (
        file:
        import file {
          inherit
            lib
            q
            linearForecast
            appMetrics
            ;
        }
      )
      [
        ./computers.nix
        ./stripe-inbox.nix
        ./harness-presence.nix
        ./whatsapp-session.nix
        ./notification-retention.nix
        ./calls.nix
        ./oauth.nix
        ./ai-editing.nix
        ./logs.nix
        ./rds.nix
        ./ses.nix
        ./cache.nix
        ./graphql-soup.nix
        ./load-balancer.nix
        ./compute.nix
        ./rum.nix
        ./ai-providers.nix
        ./agent-sessions.nix
        ./computer-capacity.nix
        ./firecracker.nix
        ./harness-runtimes.nix
        ./outlook-sync.nix
        ./regressions.nix
        ./routine-suggestions.nix
        ./search-freshness.nix
        ./storage-pool.nix
        ./macrodb.nix
        ./dynamodb.nix
        ./opensearch.nix
        ./redis.nix
        ./queues.nix
      ];

  ported = monitor: (monitor.status or "ported") == "ported";

  intervalOf = file: monitor: monitor.interval or file.interval;

  # `monitors/rds.ts` → `Datadog rds`, and `Datadog rds every 5m` for its
  # monitors that set their own interval.
  groupName =
    file: interval:
    "Datadog ${lib.removeSuffix ".ts" (baseNameOf file.source)}${
      lib.optionalString (interval != file.interval) " every ${interval}"
    }";

  # Datadog's `{{tag.name}}` (the group's tag value) in a monitor name: `f`
  # gets the tag as a Grafana label name.
  templated =
    f: name:
    lib.concatMapStrings (
      piece:
      if builtins.isList piece then
        f (builtins.replaceStrings [ "." ] [ "_" ] (builtins.head piece))
      else
        piece
    ) (builtins.split "[{][{][[]?@?([A-Za-z0-9_.]+)[]]?[.]name[}][}]" name);

  negate = {
    ">" = "<=";
    ">=" = "<";
    "<" = ">=";
    "<=" = ">";
  };

  # 12 hex digits of the monitor (and part): Grafana uids are at most 40
  # characters, and some resource names alone are longer.
  uid =
    monitor: severity:
    let
      key = monitor.monitor + lib.optionalString (monitor ? part) "/${monitor.part}";
    in
    "dd-${builtins.substring 0 12 (builtins.hashString "sha256" key)}-${
      if severity == "critical" then "crit" else "warn"
    }";

  severities = monitor: [ "critical" ] ++ lib.optional (monitor ? warning) "warning";

  # A window with no datapoints reduces to NaN, and a comparison with NaN is
  # NaN, which Grafana treats as firing; so each condition holds only for a
  # number (alerting.nix, prodRulePairWith). A KeepLast monitor's inputs
  # reduce an empty window to no value instead, and math on no value is no
  # value (Grafana checks that before `&&` short-circuits), so the condition
  # has no value and the rule no data. Warning and critical are mutually
  # exclusive bands, as Datadog's are.
  condition =
    monitor: severity:
    let
      cmp = monitor.comparator;
      critical = "$B ${cmp} ${builtins.toJSON monitor.critical}";
    in
    if severity == "critical" then
      if (monitor.noData or "OK") == "Alerting" then
        "!is_number($B) || ${critical}"
      else
        "is_number($B) && ${critical}"
    else
      "is_number($B) && $B ${cmp} ${builtins.toJSON monitor.warning} && $B ${negate.${cmp}} ${builtins.toJSON monitor.critical}";

  # The monitor with a severity's threshold moved to its recovery threshold.
  # The warning band keeps critical as its upper edge.
  resolving = monitor: severity: monitor // { ${severity} = monitor.resolve.${severity}; };

  threshold =
    monitor: severity:
    "${monitor.comparator} ${
      builtins.toJSON (if severity == "critical" then monitor.critical else monitor.warning)
    }";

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

  datadogUrl = id: "https://us5.datadoghq.com/monitors/${toString id}";
  sourceUrl = file: "https://github.com/macro-inc/macro/blob/main/infra/stacks/monitoring/${file}";
  mappingUrl = "https://github.com/macro-inc/macro/blob/main/infra/stacks/observability/nixos/grafana-provisioning/datadog/MAPPING.md";

  rule =
    file: monitor: severity:
    let
      delay = monitor.delay or 0;
      keepLast = (monitor.noData or "OK") == "KeepLast";
      # Grafana sums and counts an empty series to 0 even with dropNN, so a
      # KeepLast monitor's sum and count inputs each get a mean beside them,
      # which is no value for an empty window and leaves the value with none.
      counted = builtins.filter (
        input:
        builtins.elem (input.reducer or "last") [
          "sum"
          "count"
        ]
      ) (lib.optionals keepLast monitor.inputs);
      value =
        let
          given = monitor.value or ("$" + (builtins.head monitor.inputs).id);
        in
        if counted == [ ] then
          given
        else
          lib.concatMapStrings (input: "0 * \$${input.id}_present + ") counted + "(${given})";
      part = lib.optionalString (monitor ? part) " (${monitor.part})";
      past =
        value:
        "(is_number(${value}) && ${value} ${monitor.comparator} ${builtins.toJSON monitor.critical})";
      # 2 when the rule should fire, 0 when it should resolve, and 1 when it
      # should keep its state; the condition fires at 2 and resolves at 0.
      # NaN (a forecast's line through one point) is never past a threshold,
      # since math on NaN is NaN, which Grafana would read as firing.
      fired =
        if monitor ? recovery then
          "${past "$B"} + ${past "$R"}"
        else if monitor ? resolve then
          "(${condition monitor severity}) + (${condition (resolving monitor severity) severity})"
        else
          "2 * (${condition monitor severity})";
      held =
        if monitor ? known then "(${monitor.known}) * (${fired}) + 1 - (${monitor.known})" else fired;
      # An option the builder doesn't read would otherwise drop silently.
      unknown = builtins.attrNames (
        removeAttrs monitor [
          "monitor"
          "datadogId"
          "route"
          "name"
          "environment"
          "service"
          "inputs"
          "value"
          "comparator"
          "critical"
          "warning"
          "window"
          "delay"
          "translation"
          "comparison"
          "part"
          "interval"
          "tagLabels"
          "noData"
          "recovery"
          "known"
          "resolve"
          "status"
          "duplicateDelivery"
        ]
      );
    in
    assert lib.assertMsg (
      unknown == [ ]
    ) "${monitor.monitor}: the builder has no option ${lib.concatStringsSep ", " unknown}";
    assert lib.assertMsg (
      !(monitor ? recovery && monitor ? warning)
    ) "${monitor.monitor}: a recovery value takes a critical threshold only";
    assert lib.assertMsg (
      !(monitor ? recovery && monitor ? resolve)
    ) "${monitor.monitor}: a recovery value and recovery thresholds don't combine";
    assert lib.assertMsg (
      !(monitor ? known) || keepLast
    ) "${monitor.monitor}: `known` needs `noData = \"KeepLast\"`";
    {
      uid = uid monitor severity;
      title = "[SHADOW] ${templated (tag: "<${tag}>") monitor.name}${part} (${severity})";
      condition = "C";
      for = "0s";
      noDataState = monitor.noData or "OK";
      # A shadow rule that cannot run says nothing in Macro Alerts: its rule
      # health shows in Grafana, and the comparison with Datadog catches it.
      execErrState = "KeepLast";
      isPaused = false;
      # A rule label overrides the series label of the same name, and
      # Grafana tells alert instances apart by their merged labels, so a
      # label the series carry (a `tagLabels` value) is left to them.
      labels = removeAttrs (
        {
          shadow = "datadog";
          datadog_monitor = monitor.monitor;
          datadog_route = monitor.route;
          inherit severity;
          inherit (monitor) environment service;
        }
        // lib.optionalAttrs (monitor.duplicateDelivery or false) {
          duplicate_delivery = "datadog";
        }
      ) (lib.attrValues (monitor.tagLabels or { }));
      annotations = {
        # A tag is the label of the same name unless `tagLabels` names the
        # series label it became (`Series`, `DBInstanceIdentifier`).
        summary =
          templated (tag: "{{ $labels.${(monitor.tagLabels or { }).${tag} or tag} }}") monitor.name + part;
        description = "Shadow of Datadog monitor `${monitor.monitor}` (${monitor.route} in Datadog): it notifies, never pages, until it has fired when Datadog did. Value {{ $values.B.Value }}, fires ${threshold monitor severity}.${
          lib.optionalString (monitor.duplicateDelivery or false
          ) " Datadog's monitor posts the same alerts, so this copy is muted."
        } ${monitor.translation}";
        datadog_source = sourceUrl file.source;
        mapping_url = mappingUrl;
      }
      // lib.optionalAttrs (monitor.datadogId != null) {
        datadog_url = datadogUrl monitor.datadogId;
      };
      data =
        map (input: {
          refId = "${input.id}_query";
          inherit (input.query) datasourceUid;
          relativeTimeRange =
            let
              to = delay + (input.endsBefore or 0);
              # Grafana moves CloudWatch's end up to the next whole minute
              # (its `cloudWatchRoundUpEndTime`, on by default), so the range
              # starts a minute later to read exactly the window: no extra
              # point at the end, and an earlier window never reaches into
              # the next one.
              roundUp = if input.query.datasourceUid == "cloudwatch" then 60 else 0;
            in
            {
              from = (input.window or monitor.window) + to - roundUp;
              inherit to;
            };
          model =
            input.query.model
            // {
              refId = "${input.id}_query";
            }
            // lib.optionalAttrs (input.query.datasourceUid == "cloudwatch") {
              # CloudWatch's query id: unique in the request.
              inherit (input) id;
            };
        }) monitor.inputs
        ++ map (
          input:
          expression input.id (
            {
              type = "reduce";
              expression = "${input.id}_query";
              reducer = input.reducer or "last";
            }
            # An empty series (CloudWatch returns one, labelled, for a
            # window without points) then reduces to no value rather than
            # NaN, so the rule has no data for it and keeps its state.
            // lib.optionalAttrs keepLast { settings.mode = "dropNN"; }
          )
        ) monitor.inputs
        ++ map (
          input:
          expression "${input.id}_present" {
            type = "reduce";
            expression = "${input.id}_query";
            reducer = "mean";
            settings.mode = "dropNN";
          }
        ) counted
        ++ [
          (expression "B" {
            type = "math";
            expression = value;
          })
        ]
        ++ (
          if monitor ? recovery || monitor ? known || monitor ? resolve then
            lib.optional (monitor ? recovery) (
              expression "R" {
                type = "math";
                expression = monitor.recovery;
              }
            )
            ++ [
              # With a recovery value: 2 while both values are past the
              # threshold, 0 once both are back, so the rule resolves only
              # then, as Datadog's recovery window does. With recovery
              # thresholds: 2 past the threshold, 1 between it and its
              # recovery threshold, 0 back past both. While `known` is 0,
              # 1 whatever the values.
              (expression "D" {
                type = "math";
                expression = held;
              })
              (expression "C" {
                type = "threshold";
                expression = "D";
                conditions = [
                  {
                    evaluator = {
                      type = "gt";
                      params = [ 1.5 ];
                    };
                    unloadEvaluator = {
                      type = "lt";
                      params = [ 0.5 ];
                    };
                  }
                ];
              })
            ]
          else
            [
              (expression "C" {
                type = "math";
                expression = condition monitor severity;
              })
            ]
        );
    }
    // lib.optionalAttrs keepLast {
      missing_series_evals_to_resolve = evaluationsPerDay (intervalOf file monitor);
    };

  rulesOf = file: monitor: map (rule file monitor) (severities monitor);

  # A day of evaluations at an interval of whole minutes (`5m`).
  evaluationsPerDay = interval: 1440 / lib.toInt (lib.removeSuffix "m" interval);
in
{
  inherit
    files
    q
    ported
    intervalOf
    groupName
    uid
    severities
    threshold
    datadogUrl
    sourceUrl
    ;

  # Rule groups, one per Datadog source file and interval, in their own folder.
  groups = lib.concatMap (
    file:
    let
      monitors = builtins.filter ported file.monitors;
    in
    lib.concatMap (
      interval:
      let
        rules = lib.concatMap (rulesOf file) (
          builtins.filter (monitor: intervalOf file monitor == interval) monitors
        );
      in
      lib.optional (rules != [ ]) {
        orgId = 1;
        name = groupName file interval;
        folder = "Datadog shadow";
        inherit interval rules;
      }
    ) (lib.unique ([ file.interval ] ++ map (intervalOf file) monitors))
  ) files;
}
