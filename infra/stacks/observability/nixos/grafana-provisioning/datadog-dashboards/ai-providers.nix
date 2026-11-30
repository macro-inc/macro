{ lib, l }:
let
  env = ''deployment_environment="$env"'';
  # The AI editing worker names its environments in full (`production`,
  # `development`), so `prod` and `dev` match as prefixes.
  workerEnv = ''deployment_environment=~"$env.*"'';
  fireworks = ''provider="fireworks"'';
  # Each point sums the step before it (at least an hour; a wider step
  # still covers every hour), so the month's first point (00:00 UTC on the
  # 1st) is last month's end: dropped.
  # A step with no spend reads 0, so the running total is a line, not dots.
  hourlyFireworks = "(${
    l.deltaHistSum "$__interval" "" "macro_ai_usage_cost_usd" fireworks
  } or on () vector(0)) and on () (day_of_month() > 1 or hour() > 0)";
  # Spend so far this calendar month, as Datadog's `cumsum` of hourly sums
  # over the monitor's month_to_date window. The dashboard is in UTC, so
  # `now/M` starts on the first at 00:00 UTC, when the cap resets.
  monthToDate = title: thresholds: {
    inherit title thresholds;
    description = "Fireworks spend summed since the first of the month (UTC), every environment: the account's cap is USD 30 a month, and the API refuses calls past it. Under an absolute dashboard range the total starts at that range's start instead, so compare it with the cap only for a range starting on the first.";
    unit = "currencyUSD";
    targets = [ (l.prom "fireworks" hourlyFireworks) ];
    interval = "1h";
    timeFrom = "now/M";
    extra = {
      transformations = [
        {
          id = "calculateField";
          options = {
            mode = "cumulativeFunctions";
            cumulative = {
              field = "fireworks";
              reducer = "sum";
            };
            alias = "month to date";
            replaceFields = true;
          };
        }
      ];
    };
    status = {
      data = "dev";
      fidelity = "same";
      note = "Same hourly sums and running total. Derived from the `ai usage priced` log lines, so prod cost reaches Mimir once prod services' logs reach Loki; span export alone doesn't fill it.";
    };
  };
in
{
  uid = "ai-providers";
  title = "AI providers";
  source = "monitors/ai-providers.ts";
  # UTC, so the month-to-date panels start when the provider's cap resets.
  timezone = "utc";
  description = "Model provider accounts refusing calls (suspended, out of credit), from logs and AI editing's spans, and priced spend by provider, from the `ai usage priced` log lines.";
  variables = [ (l.envVariable "macro_ai_usage_cost_usd") ];
  links = [
    (l.dashboard "AI and agents" "macro-agents")
    (l.logs "Refusals in the logs" ''{deployment_environment="$env"} |= "ai provider account unavailable"'')
  ];
  rows = [
    {
      title = "Account failures";
      panels = [
        {
          title = "AI provider account suspended or out of credit";
          kind = "bars";
          description = "Model calls a provider refused because of the account, by provider and reason. Critical at 1 in Datadog's monitor.";
          targets = [
            (l.prom "{{provider}} {{reason}} ({{service}})" (
              l.deltaSum "$__interval" "provider, reason, service" "macro_ai_provider_account_unavailable" env
            ))
          ];
          interval = "5m";
          thresholds.critical = 1;
          w = 12;
          dataLinks = [
            (l.logs "This service's refusals" ''{service_name="''${__field.labels.service}", deployment_environment="$env"} |= "ai provider account unavailable"'')
          ];
          status = {
            data = "dev";
            fidelity = "same";
            note = "Same derived count by provider and reason; Grafana also splits by service.";
          };
        }
        {
          title = "AI provider account suspended or out of credit for AI editing";
          datadog = "AI provider account suspended or out of credit for AI editing";
          kind = "bars";
          description = "The same refusals, counted from AI editing's `ai.provider_account_unavailable` spans.";
          links = [
            (l.traces "Refusal spans" ''{resource.deployment.environment=~"$env.*" && name="ai.provider_account_unavailable"}'')
          ];
          targets = [
            (l.prom "{{provider}} {{reason}}" (
              l.deltaSum "$__interval" "provider, reason" "macro_ai_editing_provider_account_unavailable"
                workerEnv
            ))
          ];
          interval = "5m";
          thresholds.critical = 1;
          w = 12;
          status = {
            data = "none";
            fidelity = "same";
            note = "Datadog filters `env:production`; this follows the dashboard's environment, matching the worker's full names (`production`, `development`) by prefix. No AI-editing refusal has been seen in dev.";
          };
        }
      ];
    }
    {
      title = "Spend";
      panels = [
        {
          title = "Priced AI spend (USD) by provider";
          kind = "bars";
          description = "Priced model spend per day, every environment, by provider.";
          unit = "currencyUSD";
          targets = [
            (l.prom "{{provider}}" (l.deltaHistSum "1d" "provider" "macro_ai_usage_cost_usd" ""))
          ];
          interval = "1d";
          timeFrom = "now-30d";
          w = 8;
          status = {
            data = "dev";
            fidelity = "same";
            note = "Daily sums by provider, every environment, as Datadog's `{*}`.";
          };
        }
        (monthToDate "Fireworks spend nearing its monthly cap" {
          critical = 24;
          warning = 15;
        })
        (monthToDate "Fireworks spend reached its monthly cap" { critical = 30; })
        {
          title = "Spend by provider and environment, this range";
          kind = "table";
          description = "Not in Datadog: where the spend over the dashboard's range went.";
          unit = "currencyUSD";
          targets = [
            (l.promInstant "" (
              l.deltaHistSum "$__range" "provider, deployment_environment" "macro_ai_usage_cost_usd" ""
            ))
          ];
          w = 12;
          h = 7;
          extra.transformations = [
            {
              id = "organize";
              options = {
                excludeByName.Time = true;
                renameByName.Value = "USD";
              };
            }
            {
              id = "sortBy";
              options.sort = [
                {
                  field = "USD";
                  desc = true;
                }
              ];
            }
          ];
          status = {
            data = "dev";
            fidelity = "new";
            note = "New.";
          };
        }
        {
          title = "Spend per hour by provider ($env)";
          description = "Not in Datadog: the dashboard environment's hourly spend, to see a burst as it happens.";
          unit = "currencyUSD";
          kind = "bars";
          targets = [
            (l.prom "{{provider}}" (l.deltaHistSum "1h" "provider" "macro_ai_usage_cost_usd" env))
          ];
          interval = "1h";
          w = 12;
          h = 7;
          status = {
            data = "dev";
            fidelity = "new";
            note = "New.";
          };
        }
      ];
    }
    (l.alertRules ''{datadog_monitor=~"ai-provider.*"}'')
  ];
}
