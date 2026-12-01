# MSK (Kafka): consumer lag per consumer group and topic, broker health, and
# the cluster's controller and partitions; Datadog's Kafka integration views.
{ lib, aws }:
let
  inherit (aws) panel search dim;
  lag = "AWS/Kafka,\"Cluster Name\",\"Consumer Group\",Topic";
  broker = "AWS/Kafka,\"Broker ID\",\"Cluster Name\"";
  cluster = "AWS/Kafka,\"Cluster Name\"";
  groupTopic = "${dim "Consumer Group"} ${dim "Topic"}";
  brokerLabel = "broker ${dim "Broker ID"}";
  # MSK's own canary consumer.
  noCanary = "NOT canary";
  byLag =
    args:
    panel (
      {
        schema = lag;
        label = groupTopic;
        terms = noCanary;
        stat = "Maximum";
      }
      // args
    );
  byBroker =
    args:
    panel (
      {
        schema = broker;
        label = brokerLabel;
      }
      // args
    );
  byCluster =
    args:
    panel (
      {
        schema = cluster;
        label = dim "Cluster Name";
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-kafka";
  title = "AWS MSK (Kafka)";
  description = "The environment's MSK cluster from CloudWatch: how far each consumer group is behind on each topic, broker resources, and partition health. Type a consumer group or topic in Filter to narrow the lag panels.";
  rows = [
    {
      title = "Consumer lag";
      panels = [
        (byLag {
          title = "Estimated time to catch up";
          description = "EstimatedMaxTimeLag: MSK's estimate, in seconds, of how long the group needs to drain its worst partition's lag (MaxOffsetLag) at its recent consumption rate. It jumps when consumption stalls, even with little lag.";
          metric = "EstimatedMaxTimeLag";
          unit = "s";
          w = 12;
          h = 11;
        })
        (byLag {
          title = "Messages behind, all partitions";
          description = "SumOffsetLag: unconsumed messages summed over the topic's partitions. Datadog alerted above 5M and when a group hadn't caught up (below 100) in a day.";
          metric = "SumOffsetLag";
          w = 12;
          h = 11;
          thresholds = aws.warnCrit 2000000 5000000;
        })
        (byLag {
          title = "Messages behind, worst partition";
          description = "MaxOffsetLag: unconsumed messages on the partition furthest behind. High here and low in the sum means one hot or stuck partition.";
          metric = "MaxOffsetLag";
          w = 12;
        })
        (aws.timeseries {
          title = "Lag trend";
          description = "Change in SumOffsetLag per minute: below zero the group is catching up, above it falling behind.";
          w = 12;
          unit = "cpm";
          transformations = [ (aws.renameByRegex "^[A-Z] (.*)$" "$1") ];
          targets = [
            (search {
              schema = lag;
              metric = "SumOffsetLag";
              stat = "Maximum";
              label = groupTopic;
              terms = noCanary;
              refId = "A";
              id = "lag";
              hide = true;
            })
            {
              refId = "B";
              inherit (aws) datasource;
              region = "us-east-1";
              queryMode = "Metrics";
              metricQueryType = 0;
              metricEditorMode = 1;
              # RATE: change per second between consecutive points.
              expression = "RATE(lag) * 60";
              statistic = "Maximum";
              period = "";
              id = "";
              label = groupTopic;
            }
          ];
        })
      ];
    }
    {
      title = "Brokers";
      panels = [
        (aws.timeseries {
          title = "Broker CPU";
          description = "CpuUser plus CpuSystem per broker. MSK recommends staying under 60% so a broker can absorb a peer's load.";
          unit = "percent";
          min = 0;
          max = 100;
          thresholds = aws.warnCrit 60 80;
          transformations = [ (aws.renameByRegex "^[A-Z] (.*)$" "$1") ];
          targets = [
            (search {
              schema = broker;
              metric = "CpuUser";
              stat = "Average";
              label = brokerLabel;
              refId = "A";
              hide = true;
            })
            (search {
              schema = broker;
              metric = "CpuSystem";
              stat = "Average";
              label = brokerLabel;
              refId = "B";
              hide = true;
            })
            (aws.math "C" "$A + $B")
          ];
        })
        (byBroker {
          title = "Data disk used";
          description = "KafkaDataLogsDiskUsed Maximum: the log volume's fill.";
          metric = "KafkaDataLogsDiskUsed";
          stat = "Maximum";
          unit = "percent";
          max = 100;
          thresholds = aws.warnCrit 70 85;
        })
        (byBroker {
          title = "Heap after GC";
          description = "HeapMemoryAfterGC Maximum: JVM heap still in use after garbage collection.";
          metric = "HeapMemoryAfterGC";
          stat = "Maximum";
          unit = "percent";
          max = 100;
          thresholds = aws.warnCrit 60 80;
        })
        (byBroker {
          title = "Bytes in";
          description = "BytesInPerSec per broker: what producers write, before replication.";
          metric = "BytesInPerSec";
          stat = "Average";
          unit = "Bps";
        })
        (byBroker {
          title = "Bytes out";
          description = "BytesOutPerSec per broker: what consumers read.";
          metric = "BytesOutPerSec";
          stat = "Average";
          unit = "Bps";
        })
        (byBroker {
          title = "Messages in";
          description = "MessagesInPerSec per broker.";
          metric = "MessagesInPerSec";
          stat = "Average";
          unit = "cps";
        })
        (byBroker {
          title = "Under-replicated partitions";
          description = "UnderReplicatedPartitions Maximum: partitions whose followers lag the leader. Should be zero outside broker restarts.";
          metric = "UnderReplicatedPartitions";
          stat = "Maximum";
        })
        (byBroker {
          title = "Partitions under min ISR";
          description = "UnderMinIsrPartitionCount Maximum: partitions that refuse acks=all writes.";
          metric = "UnderMinIsrPartitionCount";
          stat = "Maximum";
        })
        (byBroker {
          title = "Client connections";
          description = "ClientConnectionCount per broker.";
          metric = "ClientConnectionCount";
          stat = "Maximum";
        })
        (byBroker {
          title = "Produce time";
          description = "ProduceTotalTimeMsMean: the broker's mean time to handle a produce request.";
          metric = "ProduceTotalTimeMsMean";
          stat = "Average";
          unit = "ms";
        })
        (byBroker {
          title = "Traffic shaping";
          description = "TrafficShaping per minute: packets the broker's instance dropped for exceeding its network allowance.";
          metric = "TrafficShaping";
          stat = "Sum";
          per = "minute";
        })
        (byBroker {
          title = "I/O wait";
          description = "CpuIoWait: CPU waiting on disk.";
          metric = "CpuIoWait";
          stat = "Average";
          unit = "percent";
        })
      ];
    }
    {
      title = "Cluster";
      collapsed = true;
      panels = [
        (byCluster {
          title = "Active controllers";
          description = "ActiveControllerCount Sum: exactly one in a healthy cluster.";
          metric = "ActiveControllerCount";
          stat = "Maximum";
        })
        (byCluster {
          title = "Offline partitions";
          description = "OfflinePartitionsCount Maximum: partitions with no leader; reads and writes to them fail.";
          metric = "OfflinePartitionsCount";
          stat = "Maximum";
        })
        (byCluster {
          title = "Partitions";
          description = "GlobalPartitionCount, replicas excluded.";
          metric = "GlobalPartitionCount";
          stat = "Maximum";
        })
        (byCluster {
          title = "Topics";
          description = "GlobalTopicCount.";
          metric = "GlobalTopicCount";
          stat = "Maximum";
        })
      ];
    }
  ];
}
