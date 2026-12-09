# ECS services: Datadog's ECS integration views. AWS/ECS covers every
# service; ECS/ContainerInsights (tasks, deployments, reservations) only the
# clusters with Container Insights on, and per-task series only the enhanced
# ones (cloud-storage-cluster-prod).
{ lib, aws }:
let
  inherit (aws) search timeseries dim;
  service = "AWS/ECS,ClusterName,ServiceName";
  insights = "ECS/ContainerInsights,ClusterName,ServiceName";
  perTask = "ECS/ContainerInsights,ClusterName,ServiceName,TaskId";
  perContainer = "ECS/ContainerInsights,ClusterName,ContainerName,ServiceName,TaskId";
  cluster = "ECS/ContainerInsights,ClusterName";
  # Service names end in Pulumi's random suffix: "email-service-bceb6a5".
  shortNames = [ (aws.renameByRegex "^(?:[A-Z] )?(.+)-[0-9a-f]{7}$" "$1") ];

  byService =
    {
      title,
      description,
      metric,
      stat,
      schema ? service,
      unit ? "short",
      w ? 8,
      thresholds ? null,
      max ? null,
    }:
    timeseries {
      inherit
        title
        description
        unit
        w
        thresholds
        max
        ;
      min = 0;
      transformations = shortNames;
      targets = [
        (search {
          inherit schema metric stat;
          label = dim "ServiceName";
        })
      ];
    };
in
aws.dashboard {
  uid = "aws-ecs";
  title = "AWS ECS services";
  description = "Every ECS service in the environment from CloudWatch, as Datadog's ECS integration showed it: utilization, running against desired tasks, deployments, and per-task resources. Type part of a service name in Filter to narrow every panel.";
  rows = [
    {
      title = "Services";
      panels = [
        (byService {
          title = "CPU utilization, average over tasks";
          description = "AWS/ECS CPUUtilization: CPU used over CPU reserved, averaged across the service's tasks.";
          metric = "CPUUtilization";
          stat = "Average";
          unit = "percent";
          thresholds = aws.warnCrit 80 90;
        })
        (byService {
          title = "CPU utilization, busiest task";
          description = "AWS/ECS CPUUtilization Maximum: the hottest task in each period. A gap to the average means uneven load across tasks.";
          metric = "CPUUtilization";
          stat = "Maximum";
          unit = "percent";
          thresholds = aws.warnCrit 80 90;
        })
        (byService {
          title = "Live tasks";
          description = "AWS/ECS LiveTaskCount: tasks past provisioning and not yet stopped (activating, running and draining), for every service, Container Insights or not. Container Insights clusters also report RunningTaskCount (Tasks and deployments).";
          metric = "LiveTaskCount";
          stat = "Average";
        })
        (byService {
          title = "Memory utilization, average over tasks";
          description = "AWS/ECS MemoryUtilization: memory used over memory reserved.";
          metric = "MemoryUtilization";
          stat = "Average";
          unit = "percent";
          thresholds = aws.warnCrit 80 90;
        })
        (byService {
          title = "Memory utilization, fullest task";
          description = "AWS/ECS MemoryUtilization Maximum. Tasks are killed at 100%.";
          metric = "MemoryUtilization";
          stat = "Maximum";
          unit = "percent";
          thresholds = aws.warnCrit 80 90;
        })
        (timeseries {
          title = "Tasks short of desired";
          description = "Container Insights DesiredTaskCount minus RunningTaskCount, per service: above zero while a deployment rolls, tasks crash-loop, or capacity runs out. Container Insights clusters only.";
          min = 0;
          transformations = shortNames;
          targets = [
            (search {
              schema = insights;
              metric = "DesiredTaskCount";
              stat = "Average";
              label = dim "ServiceName";
              refId = "A";
              hide = true;
            })
            (search {
              schema = insights;
              metric = "RunningTaskCount";
              stat = "Average";
              label = dim "ServiceName";
              refId = "B";
              hide = true;
            })
            (aws.math "C" "$A - $B")
          ];
        })
      ];
    }
    {
      title = "Tasks and deployments (Container Insights clusters)";
      panels = [
        (byService {
          title = "Desired tasks";
          description = "Container Insights DesiredTaskCount.";
          schema = insights;
          metric = "DesiredTaskCount";
          stat = "Average";
        })
        (byService {
          title = "Pending tasks";
          description = "Container Insights PendingTaskCount: tasks placed but not yet running (image pulls, ENI attach, health checks).";
          schema = insights;
          metric = "PendingTaskCount";
          stat = "Maximum";
        })
        (byService {
          title = "Deployments in progress";
          description = "Container Insights DeploymentCount: more than one while a rollout is under way. A service stuck at two is a deployment that never finished.";
          schema = insights;
          metric = "DeploymentCount";
          stat = "Maximum";
        })
      ];
    }
    {
      title = "Resources (Container Insights clusters)";
      collapsed = true;
      panels = [
        (byService {
          title = "CPU used (units)";
          description = "Container Insights CpuUtilized, summed over the service's tasks; 1024 units are one vCPU.";
          schema = insights;
          metric = "CpuUtilized";
          stat = "Average";
        })
        (byService {
          title = "CPU reserved (units)";
          description = "Container Insights CpuReserved: the task definitions' CPU, summed over tasks.";
          schema = insights;
          metric = "CpuReserved";
          stat = "Average";
        })
        (byService {
          title = "Memory used";
          description = "Container Insights MemoryUtilized (MiB), summed over tasks.";
          schema = insights;
          metric = "MemoryUtilized";
          stat = "Average";
          unit = "decmbytes";
        })
        (byService {
          title = "Network received";
          description = "Container Insights NetworkRxBytes per second.";
          schema = insights;
          metric = "NetworkRxBytes";
          stat = "Average";
          unit = "Bps";
        })
        (byService {
          title = "Network sent";
          description = "Container Insights NetworkTxBytes per second.";
          schema = insights;
          metric = "NetworkTxBytes";
          stat = "Average";
          unit = "Bps";
        })
        (byService {
          title = "Ephemeral storage used";
          description = "Container Insights EphemeralStorageUtilized (GB) against the task's ephemeral storage.";
          schema = insights;
          metric = "EphemeralStorageUtilized";
          stat = "Maximum";
          unit = "decgbytes";
        })
      ];
    }
    {
      title = "Per task (enhanced clusters; filter to one service first)";
      collapsed = true;
      panels = [
        (aws.text {
          content = "Per-task series exist only on clusters with enhanced Container Insights (`cloud-storage-cluster-prod`). Every task of the last two weeks is a separate CloudWatch metric, so type a service name in **Filter** before opening this row.";
          h = 2;
        })
        (timeseries {
          title = "Task CPU utilization";
          description = "Container Insights TaskCpuUtilization per task id.";
          unit = "percent";
          min = 0;
          thresholds = aws.warnCrit 80 90;
          targets = [
            (search {
              schema = perTask;
              metric = "TaskCpuUtilization";
              stat = "Average";
              label = "${dim "ServiceName"} ${dim "TaskId"}";
            })
          ];
          transformations = [ (aws.renameByRegex "^(.+)-[0-9a-f]{7} (.*)$" "$1 $2") ];
          w = 12;
        })
        (timeseries {
          title = "Task memory utilization";
          description = "Container Insights TaskMemoryUtilization per task id.";
          unit = "percent";
          min = 0;
          thresholds = aws.warnCrit 80 90;
          targets = [
            (search {
              schema = perTask;
              metric = "TaskMemoryUtilization";
              stat = "Average";
              label = "${dim "ServiceName"} ${dim "TaskId"}";
            })
          ];
          transformations = [ (aws.renameByRegex "^(.+)-[0-9a-f]{7} (.*)$" "$1 $2") ];
          w = 12;
        })
        (timeseries {
          title = "Container memory utilization";
          description = "Container Insights ContainerMemoryUtilization per container: the app against its sidecars (log router, telemetry).";
          unit = "percent";
          min = 0;
          targets = [
            (search {
              schema = perContainer;
              metric = "ContainerMemoryUtilization";
              stat = "Maximum";
              label = "${dim "ContainerName"} ${dim "TaskId"}";
            })
          ];
          w = 12;
        })
        (timeseries {
          title = "Container CPU utilization";
          description = "Container Insights ContainerCpuUtilization per container.";
          unit = "percent";
          min = 0;
          targets = [
            (search {
              schema = perContainer;
              metric = "ContainerCpuUtilization";
              stat = "Maximum";
              label = "${dim "ContainerName"} ${dim "TaskId"}";
            })
          ];
          w = 12;
        })
      ];
    }
    {
      title = "Clusters";
      collapsed = true;
      panels = [
        (timeseries {
          title = "Tasks per cluster";
          description = "Container Insights TaskCount.";
          min = 0;
          targets = [
            (search {
              schema = cluster;
              metric = "TaskCount";
              stat = "Average";
              label = dim "ClusterName";
            })
          ];
        })
        (timeseries {
          title = "Services per cluster";
          description = "Container Insights ServiceCount.";
          min = 0;
          targets = [
            (search {
              schema = cluster;
              metric = "ServiceCount";
              stat = "Average";
              label = dim "ClusterName";
            })
          ];
        })
        (timeseries {
          title = "Cluster CPU used against reserved";
          description = "Container Insights CpuUtilized and CpuReserved per cluster (units; 1024 per vCPU).";
          min = 0;
          targets = [
            (search {
              schema = cluster;
              metric = "CpuUtilized";
              stat = "Average";
              label = "${dim "ClusterName"} used";
              refId = "A";
            })
            (search {
              schema = cluster;
              metric = "CpuReserved";
              stat = "Average";
              label = "${dim "ClusterName"} reserved";
              refId = "B";
            })
          ];
        })
      ];
    }
  ];
}
