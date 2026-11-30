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
  ];
}
