# OpenSearch domains: cluster health, storage, JVM pressure, latency and
# rejections, as Datadog's OpenSearch (aws.es) integration showed them.
{ lib, aws }:
let
  inherit (aws) panel dim;
  byDomain =
    args:
    panel (
      {
        schema = "AWS/ES,ClientId,DomainName";
        label = dim "DomainName";
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-opensearch";
  title = "AWS OpenSearch";
  description = "The environment's OpenSearch domain (search) from CloudWatch: cluster status, storage, CPU and JVM pressure, search and indexing latency, and rejected work.";
  rows = [
    {
      title = "Health";
      panels = [
        (byDomain {
          title = "Cluster status red";
          description = "ClusterStatus.red Maximum: 1 while a primary shard is unassigned; searches on it fail and writes to it are refused.";
          metric = "ClusterStatus.red";
          stat = "Maximum";
          bars = true;
        })
        (byDomain {
          title = "Cluster status yellow";
          description = "ClusterStatus.yellow Maximum: 1 while a replica shard is unassigned.";
          metric = "ClusterStatus.yellow";
          stat = "Maximum";
          bars = true;
        })
        (byDomain {
          title = "Free storage";
          description = "FreeStorageSpace Minimum (summed over data nodes). Datadog's monitor warned below 20 GB and alerted below 10 GB.";
          metric = "FreeStorageSpace";
          stat = "Minimum";
          unit = "decmbytes";
        })
        (byDomain {
          title = "Data node CPU";
          description = "CPUUtilization Maximum across data nodes.";
          metric = "CPUUtilization";
          stat = "Maximum";
          unit = "percent";
          max = 100;
          thresholds = aws.warnCrit 80 90;
        })
        (byDomain {
          title = "JVM memory pressure";
          description = "JVMMemoryPressure Maximum: heap in use. Above 75% OpenSearch starts refusing work to avoid running out of memory.";
          metric = "JVMMemoryPressure";
          stat = "Maximum";
          unit = "percent";
          max = 100;
          thresholds = aws.warnCrit 75 92;
        })
        (byDomain {
          title = "Index writes blocked";
          description = "ClusterIndexWritesBlocked Maximum: 1 while writes are refused (disk full, memory pressure).";
          metric = "ClusterIndexWritesBlocked";
          stat = "Maximum";
          bars = true;
        })
      ];
    }
    {
      title = "Search and indexing";
      panels = [
        (byDomain {
          title = "Search latency";
          description = "SearchLatency Average per shard query.";
          metric = "SearchLatency";
          stat = "Average";
          unit = "ms";
        })
        (byDomain {
          title = "Indexing latency";
          description = "IndexingLatency Average.";
          metric = "IndexingLatency";
          stat = "Average";
          unit = "ms";
        })
        (byDomain {
          title = "Search rate";
          description = "SearchRate: shard queries per minute, per node, averaged.";
          metric = "SearchRate";
          stat = "Average";
          unit = "cpm";
        })
        (byDomain {
          title = "Indexing rate";
          description = "IndexingRate: indexing operations per minute, per node, averaged.";
          metric = "IndexingRate";
          stat = "Average";
          unit = "cpm";
        })
        (byDomain {
          title = "Rejected writes";
          description = "ThreadpoolWriteRejected per minute: bulk and index requests rejected because the write queue was full.";
          metric = "ThreadpoolWriteRejected";
          stat = "Sum";
          per = "minute";
        })
        (byDomain {
          title = "Rejected searches";
          description = "ThreadpoolSearchRejected per minute.";
          metric = "ThreadpoolSearchRejected";
          stat = "Sum";
          per = "minute";
        })
      ];
    }
    {
      title = "Requests and shards";
      collapsed = true;
      panels = [
        (byDomain {
          title = "5xx responses";
          description = "5xx per minute from the domain's endpoint.";
          metric = "5xx";
          stat = "Sum";
          per = "minute";
        })
        (byDomain {
          title = "Nodes";
          description = "Nodes Minimum.";
          metric = "Nodes";
          stat = "Minimum";
        })
        (byDomain {
          title = "Unassigned shards";
          description = "Shards.unassigned Maximum.";
          metric = "Shards.unassigned";
          stat = "Maximum";
        })
        (byDomain {
          title = "Searchable documents";
          description = "SearchableDocuments Maximum.";
          metric = "SearchableDocuments";
          stat = "Maximum";
        })
        (byDomain {
          title = "Master CPU";
          description = "MasterCPUUtilization Maximum.";
          metric = "MasterCPUUtilization";
          stat = "Maximum";
          unit = "percent";
        })
        (byDomain {
          title = "Snapshot failures";
          description = "AutomatedSnapshotFailure Maximum.";
          metric = "AutomatedSnapshotFailure";
          stat = "Maximum";
          bars = true;
        })
      ];
    }
  ];
}
