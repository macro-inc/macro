# infra/stacks/monitoring/monitors/harness-runtimes.ts
#
# None of these monitors is deployed to Datadog. The reattach and starvation
# ones read derived metrics, computed from agent-harness-service's spans and
# logs (infra/k8s/observability/cluster/modules/derived-metrics): dev's reach
# them today, prod's when the service's prod sending is turned on. The memory
# one reads CloudWatch Container Insights, which has prod today.
{ q, ... }:
let
  monitor =
    attrs:
    {
      datadogId = null;
      route = "notify";
      environment = "prod";
      service = "agent-harness-service";
    }
    // attrs;
  prod = metric: ''${metric}{deployment_environment="prod"}'';
  noProd = " No data until agent-harness-service's prod spans and logs reach the cluster.";
  # The agent harness's service container, per task, in the prod cluster.
  memory = metricName: {
    expression = "SEARCH('{ECS/ContainerInsights,ClusterName,ContainerName,TaskDefinitionFamily,TaskId} MetricName=\"${metricName}\" ClusterName=\"cloud-storage-cluster-prod\" ContainerName=\"service\" TaskDefinitionFamily=agent-harness-service', 'Maximum', 60)";
    label = "\${PROP('Dim.TaskId')}";
  };
in
{
  source = "monitors/harness-runtimes.ts";
  interval = "1m";
  monitors = [
    (monitor {
      monitor = "agent-runtime-reattach-dials";
      name = "[PROD] Agent runtime reattaching in a loop";
      inputs = [
        {
          id = "dials";
          query = q.prometheus "sum by (harness) (sum_over_time(${prod "macro_agent_harness_runtime_reattach"}[15m]))";
        }
      ];
      window = 900;
      comparator = ">";
      critical = 15;
      translation = "Reattach spans per `harness` in 15 minutes, from the derived metric of the same spans.${noProd}";
      comparison = "Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog, and Datadog has no series of the metric for dev or prod in the week to 2026-11-30. On dev the same query peaked at 3 that week.";
    })
    (monitor {
      monitor = "agent-runtime-reattach-sessions";
      name = "[PROD] Agent runtime reattaching too many sessions";
      inputs = [
        {
          id = "sessions";
          query = q.prometheus "histogram_sum(sum by (harness) (sum_over_time(${prod "macro_agent_harness_runtime_reattach_sessions"}[15m])))";
        }
      ];
      window = 900;
      comparator = ">";
      critical = 500;
      translation = "Sessions the reattach spans of each `harness` carried, summed over 15 minutes (a distribution: its sum).${noProd}";
    })
    (monitor {
      monitor = "agent-harness-runtime-starvation";
      name = "[PROD] Agent harness tokio runtime starving";
      inputs = [
        {
          id = "warnings";
          query = q.prometheus "sum(sum_over_time(${prod "macro_agent_harness_runtime_starvation"}[15m]))";
        }
      ];
      window = 900;
      comparator = ">";
      critical = 1000;
      translation = "Starvation warnings logged in 15 minutes, from the derived metric of the same log lines.${noProd}";
      comparison = "Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog. Its metric, on dev, 2026-11-25 22:00 to 11-30 05:45 UTC: 239 warnings here against Datadog's 264, the same 15-minute windows non-empty until 11-27 23:00 and the busiest one 17 here, 19 there. Datadog's prod peak that week was 242 in 15 minutes, under the threshold.";
    })
    (monitor {
      monitor = "agent-harness-task-memory";
      name = "[PROD] Agent harness task memory near its limit";
      tagLabels.task_arn = "Series";
      inputs = [
        {
          id = "used";
          reducer = "max";
          query = q.cloudwatchMath (memory "ContainerMemoryUtilized");
        }
        {
          id = "limit";
          reducer = "max";
          query = q.cloudwatchMath (memory "ContainerMemoryReserved");
        }
      ];
      value = "$used / $limit * 100";
      window = 900;
      comparator = ">";
      critical = 75;
      noData = "KeepLast";
      translation = "The service container's memory as a percentage of its own, at its highest over 15 minutes, per task (`Series` is the task id, the end of Datadog's `task_arn`). Container Insights' `ContainerMemoryUtilized` is memory in use without the page cache, where Datadog reads RSS: on 2026-11-30 the two tasks read 23.7% and 17.9% here against Datadog's 24.9% and 17.0%. Every family of the service matches, so a deploy keeps its tasks covered.";
      comparison = "Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog. Its query on Datadog, 2026-11-30 06:20 to 06:45 UTC, peaked at 24.9%: far from 75 in both.";
    })
  ];
}
