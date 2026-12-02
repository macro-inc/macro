# infra/stacks/monitoring/monitors/whatsapp-session.ts
{ lib, q, ... }:
let
  # The service's structured events: Datadog's `@<field>` is the record's
  # field of the same name in Loki (structured metadata).
  events =
    environment: event:
    ''{service_name="whatsapp-session-service", deployment_environment="${environment}"} | telemetry_event="${event}"'';
  # Datadog's `rollup("<how>", "@<field>")` over the records in `range` that
  # have the field as a number; a record without it, or with a value that
  # isn't one, is left out (`__error__`), as Datadog leaves it out of the
  # measure, instead of failing the evaluation.
  field =
    how: environment: event: name: range:
    q.loki ''${how}(${how}_over_time(${events environment event} | unwrap ${name} | __error__="" [${range}]))'';
  ids = {
    prod = {
      unowned = 23404559;
      churn = 23404557;
      unknown = 23404570;
      lag = 23404552;
      drain = 23404558;
    };
    dev = {
      unowned = 23404555;
      churn = 23404561;
      unknown = 23404562;
      lag = 23404560;
      drain = 23404563;
    };
  };
  # What running beside Datadog has shown so far: Datadog's prod inbound-lag
  # monitor fired, and nothing else did.
  compared =
    environment: key:
    if environment == "dev" then
      "Replay on dev's logs, 2026-11-23 08:00 to 11-30 06:00 UTC: fired in neither (Datadog has no event for it in its last 15 days)."
    else
      "None yet: prod's whatsapp-session-service logs aren't in Loki. Datadog ${
        if key == "lag" then
          "triggered 5 times and warned 5 times in its last 15 days (2026-11-15 to 11-25)"
        else
          "has no event for it in its last 15 days"
      }.";
  monitorsIn =
    environment: route:
    let
      common = {
        inherit route environment;
        service = "whatsapp-session-service";
        translation = "Datadog's log query in Loki.${
          if environment == "prod" then
            " Prod logs reach Loki when whatsapp-session-service's prod sending is turned on; until then this rule has no data."
          else
            " Validated on dev's logs."
        }";
      };
      label = "[${lib.toUpper environment}] WhatsApp sessions";
    in
    map (monitor: common // monitor) [
      {
        monitor = "whatsapp-session-unowned-accounts-${environment}";
        datadogId = ids.${environment}.unowned;
        comparison = compared environment "unowned";
        name = "${label}: accounts without an owner";
        inputs = [
          {
            id = "unowned";
            query = field "min" environment "whatsapp_session_health" "accounts_unowned" "10m";
          }
        ];
        window = 600;
        comparator = ">";
        critical = 0;
      }
      {
        monitor = "whatsapp-session-reconnect-churn-${environment}";
        datadogId = ids.${environment}.churn;
        comparison = compared environment "churn";
        name = "${label}: {{account_id.name}} reconnect churn";
        inputs = [
          {
            id = "reconnects";
            query = q.loki "sum by (account_id) (count_over_time(${events environment "whatsapp_session_reconnect"} [15m]))";
          }
        ];
        window = 900;
        comparator = ">";
        critical = 10;
        warning = 5;
      }
      {
        monitor = "whatsapp-session-unknown-sends-${environment}";
        datadogId = ids.${environment}.unknown;
        comparison = compared environment "unknown";
        name = "${label}: sends with unknown outcome";
        inputs = [
          {
            id = "sends";
            query = q.loki ''sum(count_over_time(${events environment "whatsapp_send_outcome"} | outcome="unknown" [15m]))'';
          }
        ];
        window = 900;
        comparator = ">";
        critical = 5;
        warning = 0;
      }
      {
        monitor = "whatsapp-session-inbound-lag-${environment}";
        datadogId = ids.${environment}.lag;
        comparison = compared environment "lag";
        name = "${label}: oldest unprocessed inbound event";
        inputs = [
          {
            id = "seconds";
            query =
              field "max" environment "whatsapp_session_health" "oldest_unprocessed_inbound_seconds"
                "10m";
          }
        ];
        window = 600;
        comparator = ">";
        critical = 300;
        warning = 60;
      }
      {
        monitor = "whatsapp-session-drain-duration-${environment}";
        datadogId = ids.${environment}.drain;
        comparison = compared environment "drain";
        name = "${label}: drain close to the stop timeout";
        inputs = [
          {
            id = "milliseconds";
            query = field "max" environment "whatsapp_session_drain" "drain_duration_ms" "1h";
          }
        ];
        window = 3600;
        comparator = ">";
        critical = 100000;
        warning = 80000;
      }
    ];
in
{
  source = "monitors/whatsapp-session.ts";
  interval = "1m";
  monitors = monitorsIn "prod" "notify" ++ monitorsIn "dev" "silent";
}
