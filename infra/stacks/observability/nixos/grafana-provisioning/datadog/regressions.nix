# infra/stacks/monitoring/monitors/regressions.ts
#
# Datadog's per-service anomaly monitors, as a band of 3 standard deviations
# around the service's mean over the day before the alert window, which every
# five-minute value in the window must clear. Datadog's `count_default_zero`
# reads a five-minute window without a count as 0, so for counts the day's
# mean and spread count those windows as 0 (a service with no count all day
# has a mean and spread of 0), and a window without a count keeps the alert
# window under the band; a window without a latency does too. Once firing,
# a rule resolves only when none of the last three five-minute values is
# outside the band, Datadog's 15-minute recovery window; a latency rule
# whose recovery window has no value keeps its state.
#
# The span counts and latencies come from the span metrics the cluster's
# trace sampler computes from every span before it samples
# (`traces_spanmetrics_*`). On dev they match Datadog's server request
# counts to within 1% a day. Prod spans don't reach the cluster yet: the
# services' Rust entrypoint sends their traces to Grafana in dev only.
{ q, ... }:
let
  by = "service";
  # How many standard deviations above the day's mean a service's `recent`
  # value is. `five` is the five-minute value per service. For a count,
  # `total` is the day's sum, read once, and a window without a count is 0,
  # also when the day has none at all; for a latency the day's values are
  # averaged over the windows that have one, and a service without one has
  # no band. `floor` is added to the day's variance, in the signal's unit
  # squared, so a flat day has a finite band: one event for a count, one
  # millisecond (in seconds) for a latency.
  deviations =
    {
      five,
      total ? null,
      floor ? "1",
    }:
    recent:
    let
      baseline = expr: if total != null then "(${expr} or on (${by}) (${recent} * 0))" else expr;
      mean = baseline (
        if total != null then "(${total} / 288)" else "avg_over_time((${five})[1d:5m] offset 30m)"
      );
      square = baseline (
        if total != null then
          "(sum_over_time(((${five}) ^ 2)[1d:5m] offset 30m) / 288)"
        else
          "avg_over_time(((${five}) ^ 2)[1d:5m] offset 30m)"
      );
    in
    "(${recent} - on (${by}) ${mean}) / on (${by}) sqrt(clamp_min(${square} - on (${by}) ${mean} ^ 2, 0) + ${floor})";
  # The lowest of the alert window's six five-minute values, when all six
  # have one, and the highest of the recovery window's three. A service
  # with a value in the last half hour always has an alert value: when one
  # of the six windows has none, it is 0, under the band, so the alert
  # window isn't all outside it, rather than no value, which would leave the
  # recovery value without its pair and the rule without a state. For a
  # count a window without one is also 0 in the recovery window, as
  # Datadog's `count_default_zero`; a latency's recovery window without a
  # value has none, and the rule keeps its state.
  window =
    signal:
    let
      lowest = "(min_over_time((${signal.five})[30m:5m]) and on (${by}) count_over_time((${signal.five})[30m:5m]) >= 6)";
    in
    "(${lowest} or on (${by}) ${anyZero signal})";
  recovering =
    signal:
    let
      highest = "max_over_time((${signal.five})[15m:5m])";
    in
    if signal ? total then "(${highest} or on (${by}) ${anyZero signal})" else highest;
  # 0 for each service with a value in the last half hour.
  anyZero = signal: "(max_over_time((${signal.five})[30m:5m]) * 0)";
  # Span counts per service over a range, from a selector's counter.
  spans =
    selector: range: offset:
    "sum by (${by}) (increase(traces_spanmetrics_calls_total{${selector}}[${range}]${offset}))";
  spanCount = selector: {
    five = spans selector "5m" "";
    total = spans selector "1d" " offset 30m";
  };
  errors =
    kind:
    ''deployment_environment="prod", span_kind="SPAN_KIND_${kind}", status_code="STATUS_CODE_ERROR"'';
  # A monitor's `signal` (`five`, and `total` for a count) becomes its two
  # inputs: the alert window's deviations and the recovery window's.
  band =
    attrs:
    {
      route = "notify";
      environment = "prod";
      interval = "5m";
      window = 1800;
      comparator = ">=";
      critical = 3;
      # The series carry the service; the rule's own `service` label names
      # the source of the signal only in MAPPING.md.
      tagLabels.service = by;
      inputs = [
        {
          id = "deviations";
          query = q.prometheus (deviations attrs.signal (window attrs.signal));
        }
        {
          id = "recovery";
          query = q.prometheus (deviations attrs.signal (recovering attrs.signal));
        }
      ];
      recovery = "$recovery";
    }
    // removeAttrs attrs [ "signal" ];
  agile = "Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise.";
  shape =
    what:
    "Datadog's `anomalies(…, 'agile', 3)` on ${what} per service, with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the service's mean over the day before the window, which each five-minute value of the window must clear. Once firing, it resolves only when none of the last three five-minute values is outside the band, Datadog's 15-minute recovery window.";
  noProdSpans = "No data until the services' prod spans reach the cluster.";
in
{
  source = "monitors/regressions.ts";
  interval = "1m";
  monitors = [
    (band {
      monitor = "apm-server-error-anomaly";
      duplicateDelivery = true;
      datadogId = 23404594;
      name = "[PROD] HTTP server errors abnormally high";
      service = "apm";
      signal = spanCount (errors "SERVER");
      translation = "${shape "the count of failed server spans (Datadog's `trace.http.server.request.errors`)"} The span metrics count server spans of every protocol, where Datadog's counts HTTP ones. ${agile} ${noProdSpans}";
      comparison = "No prod series to compare yet; Datadog alerted 252 times across services in its last 15 days (2026-11-15 to 11-30). The counts agree: on dev, the day to 2026-11-30 07:00 UTC, 32450 failed server spans for cloud-storage-service here and 32278 in Datadog, 24872 and 24735 for authentication-service.";
    })
    (band {
      monitor = "apm-internal-error-anomaly";
      duplicateDelivery = true;
      datadogId = 23404595;
      name = "[PROD] Internal span errors abnormally high";
      service = "apm";
      signal = spanCount ''${errors "INTERNAL"}, service!="web-app"'';
      translation = "${shape "the count of failed internal spans (Datadog's `trace.Internal.errors`), web-app excepted"} Datadog computes trace metrics from a service's top-level spans only, so it counts an internal span when it starts the service's part of a trace (a job, a worker round); the span metrics count every failed internal span, nested ones too, so their counts run several times higher and the band follows them. ${agile} ${noProdSpans}";
      comparison = "No prod series to compare yet; Datadog alerted 208 times across services in its last 15 days (2026-11-15 to 11-30). On dev, the day to 2026-11-30 07:00 UTC, 84245 failed internal spans for cloud-storage-service here against Datadog's 9483, as Datadog counts top-level spans only.";
    })
    (band {
      monitor = "apm-consumer-error-anomaly";
      datadogId = 23404597;
      name = "[PROD] Queue consumer errors abnormally high";
      service = "apm";
      signal = spanCount (errors "CONSUMER");
      translation = "${shape "the count of failed consumer spans (Datadog's `trace.Consumer.errors`)"} ${agile} ${noProdSpans}";
      comparison = "No prod series to compare yet; Datadog alerted once in its last 15 days (2026-11-15 to 11-30). On dev, the day to 2026-11-30 07:00 UTC, 210 failed consumer spans for agent-harness-service here and 215 in Datadog.";
    })
    (band {
      monitor = "apm-latency-anomaly";
      datadogId = 23404598;
      name = "[PROD] HTTP latency abnormally high";
      service = "apm";
      # A latency has no `count_default_zero`: Datadog keeps the state of a
      # window without spans.
      noData = "KeepLast";
      signal =
        let
          served = ''{deployment_environment="prod", span_kind="SPAN_KIND_SERVER", service=~"cloud-storage-service|authentication-service"}'';
        in
        {
          # The native histogram, or the fixed buckets the sampler wrote
          # before it, for a day that spans the change. A window without a
          # span has no p95 (NaN), which would make the day's mean NaN, so
          # `>= 0` leaves it out. The spread is at least a millisecond.
          five = "(histogram_quantile(0.95, sum by (${by}) (increase(traces_spanmetrics_latency${served}[5m]))) >= 0 or histogram_quantile(0.95, sum by (le, ${by}) (increase(traces_spanmetrics_latency_bucket${served}[5m]))) >= 0)";
          floor = "0.000001";
        };
      translation = "${shape "each five-minute p95 server span duration, for cloud-storage-service and authentication-service"} The p95 is interpolated within the span metrics' native histogram buckets (https://github.com/macro-inc/macro/pull/12451; before it, fixed buckets doubling from 2 ms to 16 s), where Datadog's is within 1%; the band is in seconds, its standard deviation at least 1 ms, so a flat day still has a band a few milliseconds wide. ${agile} ${noProdSpans}";
      comparison = "No prod series to compare yet; Datadog alerted 64 times across the two services in its last 15 days (2026-11-15 to 11-30).";
    })
    (band {
      monitor = "error-logs-anomaly";
      datadogId = 23404596;
      name = "[PROD] Error logs abnormally high";
      service = "logs";
      signal =
        let
          logs =
            range: offset:
            ''sum by (${by}) (sum_over_time(macro_logs_errors{deployment_environment="prod"}[${range}]${offset}))'';
        in
        {
          five = logs "5m" "";
          total = logs "1d" " offset 30m";
        };
      translation = "${shape "the prod error log count"} `macro_logs_errors` is derived from the same log records (`status:error` as error level; `service` without the environment Datadog has in some names). ${agile} No data until the services' prod logs reach the cluster.";
      comparison = "Nothing to compare yet: Datadog's monitor was alerting on 2026-11-30 and the rule has no prod series. On dev's counts the same band fires when a quiet day turns busy, for as long as the day before stays quiet (cloud-storage-service 2026-11-28 21:42 to 11-29 00:27 UTC), and on 8 of dev's 13 services in the two days to 11-30.";
    })
  ];
}
