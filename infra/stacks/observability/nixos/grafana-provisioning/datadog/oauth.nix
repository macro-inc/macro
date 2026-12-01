# infra/stacks/monitoring/monitors/oauth.ts
{ q, ... }:
let
  # The connectors crate runs in agent-harness-service, the only service
  # whose records carry a `connectors::` target (in Datadog's last 15 days
  # too). Datadog's `@target:connectors*` is a prefix match.
  connectors = ''{service_name="agent-harness-service", deployment_environment="prod"}'';
  # Datadog's `*code*` on `@error` or `@reason`: a case-sensitive substring,
  # anywhere in a value that can span lines.
  containing = codes: ''"(?s).*(${builtins.concatStringsSep "|" codes}).*"'';
  cancelled = containing [
    "access_denied"
    "user_cancelled"
    "user_canceled"
  ];
  rejected = containing [
    "invalid_client"
    "unauthorized_client"
    "incorrect_client_credentials"
  ];
  common = {
    route = "notify";
    environment = "prod";
    service = "agent-harness-service";
    datadogId = null;
  };
  arrives = " Prod logs reach Loki when agent-harness-service's prod sending is turned on; until then this rule has no data.";
in
{
  source = "monitors/oauth.ts";
  interval = "1m";
  monitors = map (monitor: common // monitor) [
    {
      monitor = "oauth-linked-token-lookup-failing";
      name = "[PROD] OAuth linked-token lookup failing";
      inputs = [
        {
          id = "failures";
          query = q.loki ''sum(count_over_time(${connectors} |~ "${
            q.words [ "failed to read linked GitHub token" ]
          }" | target=~"connectors.*" [15m]))'';
        }
      ];
      window = 900;
      comparator = ">=";
      critical = 3;
      translation = "Datadog's log query in Loki, on agent-harness-service, which runs the connectors crate.${arrives}";
    }
    {
      monitor = "oauth-connection-flow-failing";
      name = "[PROD] OAuth connection flows failing";
      # An hour of agent-harness-service's logs, its busiest service, is
      # too much to read every minute; a failure still fires within five.
      interval = "5m";
      inputs = [
        {
          id = "failures";
          query = q.loki ''sum(count_over_time(${connectors} |~ "${
            q.words [
              "exchange_code_for_token failed"
              "MCP OAuth provider rejected authorization"
              "Pipedream connect flow failed"
            ]
          }" | target=~"connectors.*" | error!~${cancelled} | reason!~${cancelled} [1h]))'';
        }
      ];
      window = 3600;
      comparator = ">=";
      critical = 3;
      translation = "Datadog's log query in Loki, on agent-harness-service, which runs the connectors crate. It evaluates every five minutes, not every minute, because each evaluation reads an hour of the service's logs.${arrives}";
    }
    {
      monitor = "oauth-client-credentials-rejected";
      name = "[PROD] OAuth app credentials rejected";
      inputs = [
        {
          id = "rejections";
          query = q.loki ''sum(count_over_time({service_name=~"agent-harness-service|authentication-service|calendar-service|contacts-service|email-service|email-service-pubsub-workers", deployment_environment="prod"} | detected_level=~"error|warn" | error=~${rejected} or reason=~${rejected} [15m]))'';
        }
      ];
      window = 900;
      comparator = ">=";
      critical = 1;
      translation = "Datadog's log query in Loki, over the services that call OAuth providers with an app's credentials (agent-harness-service's connectors, sign-in, mail, calendar and contacts). Datadog searches every prod service; reading all of them every minute costs more than the alert is worth, and in Datadog's last 15 days only agent-harness-service logged a match. Prod logs reach Loki as each service's prod sending is turned on; until then this rule has no data.";
    }
  ];
}
