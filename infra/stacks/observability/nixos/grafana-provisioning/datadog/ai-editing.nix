# infra/stacks/monitoring/monitors/ai-editing.ts
{ q, ... }:
{
  source = "monitors/ai-editing.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "ai-editing-requests-failing";
      datadogId = 22779855;
      route = "notify";
      name = "[PROD] AI editing requests failing for callers";
      environment = "prod";
      service = "ai-editing-worker";
      inputs = [
        {
          id = "failures";
          query = q.loki ''sum(count_over_time({service_name=~"document-cognition-service|cloud-storage-service", deployment_environment="prod"} |~ "${
            q.words [
              "editing worker returned"
              "editing worker request failed"
            ]
          }" [1h]))'';
        }
      ];
      window = 3600;
      comparator = ">";
      critical = 25;
      warning = 12;
      translation = "Datadog's log query in Loki, over both callers' logs. Prod logs reach Loki as each caller's prod sending is turned on; until then this rule has no data. Datadog found no such line in its last 15 days.";
      comparison = "None yet: the callers' prod logs aren't in Loki. Datadog has no event for it in its last 15 days.";
    }
    {
      monitor = "ai-editing-worker-errors";
      datadogId = 22779854;
      route = "notify";
      name = "[PROD] AI editing worker returning errors";
      environment = "prod";
      service = "ai-editing-worker";
      inputs = [
        {
          id = "percent";
          query =
            let
              served =
                status:
                ''sum(increase(traces_spanmetrics_calls_total{deployment_environment="production", service="ai-editing-worker", span_kind="SPAN_KIND_SERVER"${status}}[1h]))'';
            in
            q.prometheus "100 * ${served '', status_code="STATUS_CODE_ERROR"''} / ${served ""}";
        }
      ];
      window = 3600;
      delay = 60;
      comparator = ">";
      critical = 50;
      warning = 20;
      translation = "Failed served requests as a percentage of all of them over the hour, from the span metrics the cluster's trace sampler counts from every span (Datadog's `trace.http.server.request.errors` over `.hits`). An hour without requests, or with no failure since the sampler last restarted, has no value, which is OK. The worker's production spans don't reach the cluster yet; its development ones do.";
      comparison = "On development, the 7 days to 2026-11-30: 1510 served requests in the last day here and 1524 in Datadog, and no failed one in either. Datadog has no event for it in its last 15 days.";
    }
  ];
}
