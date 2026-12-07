# infra/stacks/monitoring/monitors/calls.ts
{ q, ... }:
{
  source = "monitors/calls.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "native-call-push-failing";
      datadogId = 23404575;
      route = "notify";
      name = "[PROD] Native call pushes failing";
      environment = "prod";
      service = "cloud-storage-service";
      inputs = [
        {
          id = "failures";
          # Datadog's `-@error:*disabled?or?no?longer?exists*`: `?` is any
          # one character, and the match is case-sensitive.
          query = q.loki ''sum(count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} |~ "${
            q.words [ "voip push: SNS delivery failed" ]
          }" | error!~"(?s).*disabled.or.no.longer.exists.*" [1h]))'';
        }
      ];
      window = 3600;
      comparator = ">=";
      critical = 1;
      translation = "Datadog's log query in Loki. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data. Datadog found no such line in its last 15 days.";
      comparison = "None yet: prod's cloud-storage-service logs aren't in Loki. Datadog has no event for it in its last 15 days.";
    }
  ];
}
