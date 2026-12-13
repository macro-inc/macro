# infra/stacks/monitoring/monitors/logs.ts
{ q, ... }:
let
  # Datadog's `-@error:(*JwtExpired* OR *jwt?is?expired* OR *jwt?expired*)`:
  # case-sensitive substrings, `?` any one character.
  dssErrors =
    environment: range:
    q.loki ''sum(count_over_time({service_name="cloud-storage-service", deployment_environment="${environment}"} | detected_level="error" | error!~"(?s).*(JwtExpired|jwt.is.expired|jwt.expired).*" [${range}]))'';
  # The channel invite monitors read a log notification-service no longer
  # writes.
  invites = "notification-service no longer logs `processing message` with a `notification_event_type` or `sender_id` field: nothing in the code writes that line, and Datadog has none in its last 15 days, so Datadog's monitor counts nothing and stays OK. A Grafana rule would read nothing too. Counting invites per sender needs the code that sends them to log or count them with the sender, and a rule on that.";
in
{
  source = "monitors/logs.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "macroai-error-logs";
      datadogId = 440085;
      route = "notify";
      name = "[MACROAI] Increase in Error logs";
      status = "not-ported";
      reason = "No stack in this repository deploys macroai-query-service, macroai-store-service or macroai-proxy-service, and none of them logged anything in Datadog's last 15 days: Datadog's monitor counts nothing.";
    }
    {
      monitor = "macroapi-error-logs";
      datadogId = 440088;
      route = "notify";
      name = "[MACROAPI] Increase in Error Logs";
      status = "not-ported";
      reason = "macro-gql-service-prod is not deployed from this repository and sends its logs only to Datadog (263 error lines in Datadog's last 15 days, under 20 a day against a threshold of 50 in 5 minutes); none reach Loki. Port it if the service's logs reach the cluster.";
    }
    {
      monitor = "dss-errors-dev";
      datadogId = 1013923;
      route = "silent";
      name = "[DEV] Increased number of errors for DSS";
      environment = "dev";
      service = "cloud-storage-service";
      inputs = [
        {
          id = "errors";
          query = dssErrors "dev" "5m";
        }
      ];
      window = 300;
      comparator = ">";
      critical = 200;
      warning = 100;
      translation = "Datadog's log query in Loki, on dev's logs. It replaces the dev migration rules `dd-1013923-critical` and `dd-1013923-warning`, which matched the word `error` in the message rather than the record's level.";
      comparison = "Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: 29 of Datadog's 32 episodes match, each start and end within a minute but one critical start 5 minutes late (11-24 21:53), and every critical episode is among them. The 3 missed are warning-only episodes of 1 to 4 minutes (11-24 08:25, 11-25 17:36 and 17:38), where Loki counted 98 and 99 lines against Datadog's more than 100.";
    }
    {
      monitor = "dss-errors-prod";
      duplicateDelivery = true;
      datadogId = 1062128;
      route = "notify";
      name = "[PROD] Increased number of errors for DSS";
      environment = "prod";
      service = "cloud-storage-service";
      inputs = [
        {
          id = "errors";
          query = dssErrors "prod" "15m";
        }
      ];
      window = 900;
      comparator = ">";
      critical = 1500;
      resolve.critical = 600;
      translation = "Datadog's log query in Loki. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.";
      comparison = "None yet: prod's cloud-storage-service logs aren't in Loki. Datadog triggered 53 times in its last 15 days (2026-11-15 to 11-30).";
    }
    {
      monitor = "error-logs-overall";
      datadogId = 1067730;
      route = "notify";
      name = "[PROD] Increase in Error Logs";
      environment = "prod";
      service = "email-service-pubsub-workers";
      inputs = [
        {
          id = "errors";
          query = q.loki ''sum(count_over_time({service_name="email-service-pubsub-workers", deployment_environment="prod"} |~ "(?i)\\berror\\b" [5m]))'';
        }
      ];
      window = 300;
      comparator = ">";
      critical = 25000;
      warning = 10000;
      translation = "Datadog counts lines with the word `error` from services whose Datadog name ends in `-prod`, less macroai-proxy-service-prod's. In Datadog's last week those were email-service-pubsub-workers-prod (1.4 million), two Lambdas whose logs stay in CloudWatch Logs (ws-api-gateway-authorizer-lambda-prod, 68 thousand; docx-unzip-lambda-prod, under a thousand) and macro-gql-service-prod (92, Datadog only); macroai-proxy-service-prod logged nothing. Services named without the suffix, as the newer ones are, never counted, except the document processor's (`service:document-processor* @env:prod`), whose services end in `-prod` in prod anyway, logged no line with `error` in Datadog's last 15 days and send no logs to Loki; this rule leaves it out. This reads email-service-pubsub-workers' prod logs, the only one of them that reaches Loki, once its prod sending is turned on; until then this rule has no data.";
      comparison = "None yet: prod's email-service-pubsub-workers logs aren't in Loki. Datadog triggered once and warned 6 times in its last 15 days (2026-11-18 to 11-28).";
    }
    {
      monitor = "graphql-redis-connect";
      datadogId = 1082626;
      route = "notify";
      name = "[MACROAPI] GraphQL could not connect to Redis";
      status = "not-ported";
      reason = "macro-gql-service-prod is not deployed from this repository and sends its logs only to Datadog, which has no such line in its last 15 days; none reach Loki. Port it if the service's logs reach the cluster.";
    }
    {
      monitor = "high-channel-invites";
      datadogId = 1333499;
      route = "notify";
      name = "High Channel Invites";
      status = "not-ported";
      reason = invites;
    }
    {
      monitor = "channel-invite-spam-dev";
      datadogId = 4876245;
      route = "silent";
      name = "[Channel Invites] [DEV] Potential Email Spam on Channel Invites";
      status = "not-ported";
      reason = "${invites} The dev migration rules `dd-4876245-critical` and `dd-4876245-warning`, which read the same line in Loki, are deleted.";
    }
    {
      monitor = "channel-invite-spam-prod";
      datadogId = 4876618;
      route = "notify";
      name = "[Channel Invites] [PROD] Potential Email Spam on Channel Invites";
      status = "not-ported";
      reason = invites;
    }
  ];
}
