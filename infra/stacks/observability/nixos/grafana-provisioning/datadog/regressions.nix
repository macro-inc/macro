# infra/stacks/monitoring/monitors/regressions.ts
#
# Datadog's per-service anomaly monitors, as a band of 3 standard deviations
# around the service's mean over the day before the alert window, which every
# five-minute count in the window must clear. Datadog's `count_default_zero`
# reads a five-minute window without a count as 0, so the day's mean and
# spread count those windows as 0 and a window without a count keeps the
# alert window under the band.
{ q, ... }:
let
  anomaly =
    {
      series,
      by ? "service",
    }:
    let
      five = "sum by (${by}) (sum_over_time(${series}[5m]))";
      # Each five-minute count of the last 30 minutes, the lowest when all
      # six have one.
      recent = "(min_over_time((${five})[30m:5m]) and on (${by}) count_over_time((${five})[30m:5m]) >= 6)";
      # The day before, as 288 five-minute counts.
      mean = "(sum by (${by}) (sum_over_time(${series}[1d] offset 30m)) / 288)";
      square = "(sum_over_time(((${five}) ^ 2)[1d:5m] offset 30m) / 288)";
    in
    # How many standard deviations above the mean the lowest count is (+1
    # keeps a flat day finite).
    "(${recent} - on (${by}) ${mean}) / on (${by}) sqrt(clamp_min(${square} - on (${by}) ${mean} ^ 2, 0) + 1)";
  band =
    attrs:
    {
      datadogId = null;
      route = "notify";
      environment = "prod";
      interval = "5m";
      window = 1800;
      comparator = ">=";
      critical = 3;
      # Datadog's recovery window: it resolves once 15 minutes pass with no
      # point outside the band.
      keepFiringFor = "15m";
    }
    // attrs;
in
{
  source = "monitors/regressions.ts";
  interval = "1m";
  monitors = [
    (band {
      monitor = "error-logs-anomaly";
      datadogId = 23404596;
      name = "[PROD] Error logs abnormally high";
      service = "logs";
      tagLabels.service = "service";
      inputs = [
        {
          id = "deviations";
          query = q.prometheus (anomaly {
            series = ''macro_logs_errors{deployment_environment="prod"}'';
          });
        }
      ];
      translation = "Datadog's `anomalies(…, 'agile', 3)` on the prod error log count per service, with its whole 30-minute alert window above the band, as a band of 3 standard deviations around the service's mean over the day before the window, which each five-minute count of the window must clear. `macro_logs_errors` is derived from the same log records (`status:error` as error level; `service` without the environment Datadog has in some names). It keeps firing for 15 minutes after the window last cleared the band, for Datadog's 15-minute recovery window. Datadog's agile model also follows the weekly and daily pattern and adjusts to level shifts, so it fires on less than this band does after a lasting rise. No data until the services' prod logs reach the cluster.";
      comparison = "Nothing to compare yet: Datadog's monitor was alerting on 2026-11-30 and the rule has no prod series. On dev's counts the same band fires when a quiet day turns busy, for as long as the day before stays quiet (cloud-storage-service 2026-11-28 21:42 to 11-29 00:27 UTC), and on 8 of dev's 13 services in the two days to 11-30.";
    })
  ];
}
