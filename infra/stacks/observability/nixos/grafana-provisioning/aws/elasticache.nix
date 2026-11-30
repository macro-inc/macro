# ElastiCache (Redis/Valkey) nodes: Datadog's ElastiCache integration views.
{ lib, aws }:
let
  inherit (aws) panel dim;
  byNode =
    args:
    panel (
      {
        schema = "AWS/ElastiCache,CacheClusterId";
        label = dim "CacheClusterId";
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-elasticache";
  title = "AWS ElastiCache";
  description = "Every ElastiCache node in the environment from CloudWatch: CPU, memory, evictions, hit rate, connections and replication, as Datadog's ElastiCache integration showed them.";
  rows = [
    {
      title = "Nodes";
      panels = [
        (byNode {
          title = "Engine CPU";
          description = "EngineCPUUtilization: the Redis main thread's CPU. It saturates long before host CPU does.";
          metric = "EngineCPUUtilization";
          stat = "Maximum";
          unit = "percent";
          max = 100;
          thresholds = aws.warnCrit 80 90;
        })
        (byNode {
          title = "Memory used";
          description = "DatabaseMemoryUsagePercentage Maximum: data against maxmemory. The prod macro-cache alert fires above 90%.";
          metric = "DatabaseMemoryUsagePercentage";
          stat = "Maximum";
          unit = "percent";
          max = 100;
          thresholds = aws.warnCrit 80 90;
        })
        (byNode {
          title = "Evictions";
          description = "Evictions per minute: keys dropped to make room.";
          metric = "Evictions";
          stat = "Sum";
          per = "minute";
        })
        (byNode {
          title = "Hit rate";
          description = "CacheHitRate: hits over all key lookups.";
          metric = "CacheHitRate";
          stat = "Average";
          unit = "percent";
          max = 100;
          legendSort = "Last *";
        })
        (byNode {
          title = "Connections";
          description = "CurrConnections Maximum.";
          metric = "CurrConnections";
          stat = "Maximum";
        })
        (byNode {
          title = "New connections";
          description = "NewConnections per minute. A steady high rate is a client that doesn't pool.";
          metric = "NewConnections";
          stat = "Sum";
          per = "minute";
        })
        (byNode {
          title = "Host CPU";
          description = "CPUUtilization of the node's host.";
          metric = "CPUUtilization";
          stat = "Maximum";
          unit = "percent";
          max = 100;
        })
        (byNode {
          title = "Commands";
          description = "ProcessedCommands per second: every command the node ran.";
          metric = "ProcessedCommands";
          stat = "Sum";
          per = "second";
          unit = "ops";
        })
        (byNode {
          title = "Replication lag";
          description = "ReplicationLag Maximum on replicas.";
          metric = "ReplicationLag";
          stat = "Maximum";
          unit = "s";
        })
      ];
    }
    {
      title = "Network and keys";
      collapsed = true;
      panels = [
        (byNode {
          title = "Network in";
          description = "NetworkBytesIn per second.";
          metric = "NetworkBytesIn";
          stat = "Sum";
          per = "second";
          unit = "Bps";
        })
        (byNode {
          title = "Network out";
          description = "NetworkBytesOut per second.";
          metric = "NetworkBytesOut";
          stat = "Sum";
          per = "second";
          unit = "Bps";
        })
        (byNode {
          title = "Bandwidth allowance exceeded";
          description = "NetworkBandwidthOutAllowanceExceeded per minute: packets shaped because the node type's bandwidth ran out.";
          metric = "NetworkBandwidthOutAllowanceExceeded";
          stat = "Sum";
          per = "minute";
        })
        (byNode {
          title = "Keys";
          description = "CurrItems Maximum.";
          metric = "CurrItems";
          stat = "Maximum";
        })
        (byNode {
          title = "Freeable memory";
          description = "FreeableMemory Minimum on the host.";
          metric = "FreeableMemory";
          stat = "Minimum";
          unit = "bytes";
        })
        (byNode {
          title = "Get latency";
          description = "GetTypeCmdsLatency Average: server-side latency of read commands.";
          metric = "GetTypeCmdsLatency";
          stat = "Average";
          unit = "µs";
        })
      ];
    }
  ];
}
