{ lib, l }:
let
  env = ''deployment_environment="$env"'';
  reattach =
    env:
    ''{resource.service.name="agent-harness-service" && resource.deployment.environment="${env}" && name="agent.runtime.reattach"}'';
  starvationLogs =
    env:
    ''{service_name="agent-harness-service", deployment_environment="${env}"} |= "tokio runtime starvation detected"'';
  dev = {
    data = "dev";
    fidelity = "same";
    note = "Prod when agent-harness-service copies its telemetry (#12364).";
  };
  histogramSum =
    window: by: metric: selector:
    "histogram_sum(${l.deltaSum window by metric selector})";
in
{
  uid = "agent-harness-runtimes";
  title = "Agent harness runtimes";
  source = "monitors/harness-runtimes.ts";
  description = "Agent runtime reattach in agent-harness-service: dials and sessions per runtime, how sessions were handled, and tokio runtime starvation. Counted from every span and log line before sampling (derived metrics). Runbook: docs/runbooks/agent-harness-runtimes.md.";
  variables = [ (l.envVariable "macro_agent_harness_runtime_reattach") ];
  links = [ (l.traces "Reattach traces" (reattach "$env")) ];
  rows = [
    {
      title = "Reattach";
      panels = [
        {
          title = "Reattach dials by runtime";
          kind = "bars";
          description = "`agent.runtime.reattach` spans per step, by harness. Click a bar for that runtime's reattach traces.";
          targets = [
            (l.prom "{{harness}}" (
              l.deltaSum "$__interval" "harness" "macro_agent_harness_runtime_reattach" env
            ))
          ];
          interval = "1m";
          dataLinks = [
            (l.traces "Reattach traces of this runtime" ''{resource.service.name="agent-harness-service" && resource.deployment.environment="$env" && name="agent.runtime.reattach" && span.harness="''${__field.labels.harness}"}'')
          ];
          status = dev;
        }
        {
          title = "Sessions reattached by outcome";
          kind = "bars";
          description = "Sessions each dial handled, summed per step.";
          targets =
            map
              (
                outcome:
                l.prom outcome (histogramSum "$__interval" "" "macro_agent_harness_runtime_reattach_${outcome}" env)
              )
              [
                "eager"
                "lazy"
                "skipped"
                "failures"
              ];
          interval = "1m";
          links = [
            (l.traces "Reattaches with failures" ''{resource.service.name="agent-harness-service" && resource.deployment.environment="$env" && name="agent.runtime.reattach" && span.agent.runtime.reattach_failures > 0}'')
          ];
          status = dev;
        }
        {
          title = "Tokio runtime starvation warnings";
          kind = "bars";
          description = "`tokio runtime starvation detected` warnings per step: a 250 ms tick ran late.";
          targets = [
            (l.prom "warnings" (l.deltaSum "$__interval" "" "macro_agent_harness_runtime_starvation" env))
          ];
          interval = "1m";
          links = [ (l.logs "Starvation warnings" (starvationLogs "$env")) ];
          status = dev;
        }
      ];
    }
    {
      title = "Monitor windows";
      description = "What each Datadog monitor evaluates, over its window, against its threshold.";
      panels = [
        {
          title = "Agent runtime reattaching in a loop";
          description = "Dials with sessions to reattach per runtime over the 15 minutes before each point, as the monitor evaluates them.";
          targets = [
            (l.prom "{{harness}}" (
              l.deltaSum "15m" "harness" "macro_agent_harness_runtime_reattach_with_sessions" env
            ))
          ];
          thresholds.critical = 15;
          w = 6;
          dataLinks = [
            (l.traces "Reattach traces of this runtime" ''{resource.service.name="agent-harness-service" && resource.deployment.environment="$env" && name="agent.runtime.reattach" && span.harness="''${__field.labels.harness}"}'')
          ];
          status = dev;
        }
        {
          title = "Agent runtime reattaching too many sessions";
          description = "Sessions bound to a runtime's dials over 15 minutes.";
          targets = [
            (l.prom "{{harness}}" (
              histogramSum "15m" "harness" "macro_agent_harness_runtime_reattach_sessions" env
            ))
          ];
          thresholds.critical = 500;
          w = 6;
          status = dev;
        }
        {
          title = "Agent harness tokio runtime starving";
          description = "Starvation warnings over 15 minutes, every replica.";
          targets = [
            (l.prom "warnings" (l.deltaSum "15m" "" "macro_agent_harness_runtime_starvation" env))
          ];
          thresholds.critical = 1000;
          w = 6;
          links = [ (l.logs "Starvation warnings" (starvationLogs "$env")) ];
          status = dev;
        }
        {
          title = "Agent harness task memory near its limit";
          description = "The service container's memory, page cache excluded, against its limit, per task, from ECS task stats (Alloy sidecar). Datadog reads the container's resident memory.";
          unit = "percent";
          targets = [
            (l.prom "{{aws_ecs_task_arn}}" ''100 * 1048576 * max by (aws_ecs_task_arn) (container_memory_utilized_Megabytes{job="agent-harness-service", container_name="service", ${env}}) / max by (aws_ecs_task_arn) (container_memory_usage_limit_Bytes{job="agent-harness-service", container_name="service", ${env}})'')
          ];
          thresholds.critical = 75;
          w = 6;
          status = {
            data = "dev";
            fidelity = "approx";
            note = "ECS's utilized memory (usage less page cache) for Datadog's resident memory. Prod with #12364.";
          };
        }
      ];
    }
  ];
}
