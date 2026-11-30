# infra/stacks/monitoring/monitors/routine-suggestions.ts
{ q, ... }:
let
  generations =
    filter:
    ''sum(sum_over_time(macro_routine_suggestions_generation{deployment_environment="prod", ${filter}}[1h]))'';
in
{
  source = "monitors/routine-suggestions.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "routine-suggestions-failures";
      datadogId = null;
      route = "notify";
      name = "[PROD] Routine suggestion generations failing";
      environment = "prod";
      service = "agent-harness-service";
      inputs = [
        {
          id = "share";
          query = q.prometheus ''${generations ''outcome="failed"''} / (${generations ''outcome!="cancelled"''} + 20)'';
        }
      ];
      window = 3600;
      comparator = ">";
      critical = 0.1;
      translation = "Failed onboarding generations in an hour over those not cancelled plus 20, from the derived metric of agent-harness-service's `routine_suggestions.generated` log records. No failure means no value, which is OK. No data until agent-harness-service's prod logs reach the cluster; no environment logged a generation in the week to 2026-11-30.";
    }
  ];
}
