# infra/stacks/monitoring/monitors/ai-providers.ts
{ q, ... }:
let
  # Each provider's monthly cap in USD (`MONTHLY_CAPS` in the source).
  caps = [
    {
      provider = "fireworks";
      name = "Fireworks";
      usd = 30;
    }
  ];
  # Priced spend this calendar month (UTC), summed across environments as the
  # cap is per account: the five-minute sums since the 1st. `time() - 1` puts
  # midnight's sample in the month it ends.
  monthToDate =
    provider:
    ''sum_over_time((histogram_sum(sum(sum_over_time(macro_ai_usage_cost_usd{provider="${provider}"}[5m]))) and on () (month(vector(time() - 1)) == on () month(last_over_time(vector(time())[1m:1m] @ end()))))[31d:5m]) or vector(0)'';
  spend =
    cap: attrs:
    {
      datadogId = null;
      route = "notify";
      environment = "prod";
      service = "agent-harness-service";
      # Five-minute steps over a month: its own group, evaluated every five
      # minutes. The query reads its month itself; the window only ends it
      # at the evaluation.
      interval = "5m";
      window = 300;
      inputs = [
        {
          id = "usd";
          query = q.prometheus (monthToDate cap.provider);
        }
      ];
      comparator = ">=";
      translation = "Datadog's `sum(current_1mo)` of the priced spend distribution, from the derived metric of the same `ai usage priced` log records: the sum of the costs logged since the 1st (UTC), every environment's, as the cap is per account. On 2026-11-30 Datadog had $7.95 this month for ${cap.name} ($7.84 of it prod), and here $0.02, as only dev and local logs reach the cluster; it reads prod's once agent-harness-service's prod logs do.";
    }
    // attrs;
in
{
  source = "monitors/ai-providers.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "ai-provider-account-unavailable";
      datadogId = null;
      route = "page";
      name = "[PROD] AI provider account suspended or out of credit";
      environment = "prod";
      service = "agent-harness-service";
      inputs = [
        {
          id = "unavailable";
          # A derived metric: delta samples, so `sum_over_time`.
          query = q.prometheus ''sum by (provider, reason) (sum_over_time(macro_ai_provider_account_unavailable{deployment_environment="prod"}[5m]))'';
        }
      ];
      window = 300;
      comparator = ">=";
      critical = 1;
      translation = "The derived metric `macro_ai_provider_account_unavailable`, computed from the same log lines. On dev's it finds fireworks `suspended` (29 in a five-minute window this week). Prod logs reach it when agent-harness-service's prod sending is turned on.";
    }
    {
      monitor = "ai-editing-provider-account-unavailable";
      datadogId = null;
      route = "notify";
      name = "[PROD] AI provider account suspended or out of credit for AI editing";
      environment = "prod";
      service = "ai-editing-worker";
      inputs = [
        {
          id = "refused";
          query = q.prometheus ''sum by (provider, reason) (sum_over_time(macro_ai_editing_provider_account_unavailable{deployment_environment="production"}[5m]))'';
        }
      ];
      window = 300;
      comparator = ">=";
      critical = 1;
      translation = "The derived metric of the same `ai.provider_account_unavailable` spans, per provider and reason; the editing worker's prod environment is `production`. The worker's spans reach the cluster from local and load-test runs only (two series in the week to 2026-11-30, both local), so no data until its prod spans do.";
    }
  ]
  ++ builtins.concatMap (cap: [
    (spend cap {
      monitor = "ai-${cap.provider}-spend-nearing-cap";
      name = "[PROD] ${cap.name} spend nearing its monthly cap";
      critical = cap.usd * 0.8;
      warning = cap.usd * 0.5;
    })
    (spend cap {
      monitor = "ai-${cap.provider}-spend-reached-cap";
      name = "[PROD] ${cap.name} spend reached its monthly cap";
      critical = cap.usd;
    })
  ]) caps;
}
