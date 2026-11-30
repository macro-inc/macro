# infra/stacks/monitoring/monitors/stripe-inbox.ts
{ q, ... }:
let
  # Datadog's `"<phrase>"` terms as one case-insensitive regex of whole words,
  # counted per `by`.
  lines =
    {
      environment,
      phrases,
      errorsOnly,
      by,
      range,
    }:
    q.loki ''sum by (${by}) (count_over_time({service_name="authentication-service", deployment_environment="${environment}"} |~ "(?i)\\b(${builtins.concatStringsSep "|" phrases})\\b"${
      if errorsOnly then ''| detected_level="error"'' else ""
    } [${range}]))'';
  translation = "Datadog's log query in Loki, per `consumer`. Validated on dev's logs, where the same query finds `personal_plan` dead cursors and `computers` backlog lines. Prod logs reach Loki when authentication-service's prod sending is turned on; until then this rule has no data.";
  devTranslation = "Datadog's log query in Loki, per `consumer`, on dev's logs.";
  deadLetter = environment: route: {
    monitor = "stripe-inbox-dead-letter-${environment}";
    datadogId = null;
    inherit route environment;
    name = "[${if environment == "prod" then "PROD" else "DEV"}] Stripe inbox: {{consumer.name}} dead-lettered an event";
    service = "authentication-service";
    inputs = [
      {
        id = "lines";
        query = lines {
          inherit environment;
          phrases = [
            "stripe inbox cursor dead-lettered"
            "stripe inbox dead cursors"
          ];
          errorsOnly = true;
          by = "consumer";
          range = "30m";
        };
      }
    ];
    window = 1800;
    comparator = ">";
    critical = 0;
    translation = if environment == "prod" then translation else devTranslation;
  };
  backlog = environment: route: {
    monitor = "stripe-inbox-backlog-${environment}";
    datadogId = null;
    inherit route environment;
    name = "[${if environment == "prod" then "PROD" else "DEV"}] Stripe inbox: {{consumer.name}} is applying events late";
    service = "authentication-service";
    inputs = [
      {
        id = "lines";
        query = lines {
          inherit environment;
          phrases = [ "stripe inbox backlog" ];
          errorsOnly = false;
          by = "consumer";
          range = "15m";
        };
      }
    ];
    window = 900;
    comparator = ">";
    critical = 5;
    translation = if environment == "prod" then translation else devTranslation;
  };
  audit = environment: route: {
    monitor = "stripe-audit-mismatch-${environment}";
    datadogId = null;
    inherit route environment;
    name = "[${if environment == "prod" then "PROD" else "DEV"}] Stripe audit: {{kind.name}} mismatch";
    service = "authentication-service";
    # A day of authentication-service's logs is too much to read every
    # minute; a mismatch in the last day still fires within 15 minutes.
    interval = "15m";
    inputs = [
      {
        id = "lines";
        query = lines {
          inherit environment;
          phrases = [ "stripe audit mismatch" ];
          errorsOnly = false;
          by = "kind";
          range = "1d";
        };
      }
    ];
    window = 86400;
    comparator = ">";
    critical = 0;
    translation = "Datadog's log query in Loki, per `kind`, ${
      if environment == "prod" then
        "once authentication-service's prod logs reach Loki"
      else
        "on dev's logs"
    }. It evaluates every 15 minutes, not every minute, because each evaluation reads a day of the service's logs.";
  };
in
{
  source = "monitors/stripe-inbox.ts";
  interval = "1m";
  monitors = [
    (deadLetter "prod" "page")
    (backlog "prod" "page")
    (deadLetter "dev" "silent")
    (backlog "dev" "silent")
    (audit "prod" "notify")
    (audit "dev" "silent")
  ];
}
