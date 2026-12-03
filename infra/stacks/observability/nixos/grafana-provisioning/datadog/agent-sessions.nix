# infra/stacks/monitoring/monitors/agent-sessions.ts
{ q, ... }:
let
  calls = metric: ''sum(sum_over_time(${metric}{deployment_environment="prod"}[1h]))'';
in
{
  source = "monitors/agent-sessions.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "agent-tool-failures";
      datadogId = null;
      route = "notify";
      name = "[PROD] Agent session tool calls failing (%)";
      environment = "prod";
      service = "agent-harness-service";
      inputs = [
        {
          id = "failing";
          query = q.prometheus "100 * ${calls "macro_agent_tool_errors"} / ${calls "macro_agent_tool_calls"}";
        }
      ];
      window = 3600;
      comparator = ">";
      critical = 20;
      warning = 14;
      translation = "Failed session tool calls as a percentage of all of them in an hour, from the derived metrics of the same `execute_tool` spans. An hour without a failure has no value, which is OK. No data until agent-harness-service's prod spans reach the cluster.";
    }
  ];
}
