# RDS instances and RDS Proxy: Datadog's RDS integration views, per instance
# and per proxy.
{ lib, aws }:
let
  inherit (aws) panel dim;
  byDb =
    args:
    panel (
      {
        schema = "AWS/RDS,DBInstanceIdentifier";
        label = dim "DBInstanceIdentifier";
      }
      // args
    );
  byProxy =
    args:
    panel (
      {
        schema = "AWS/RDS,ProxyName";
        label = dim "ProxyName";
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-rds";
  title = "AWS RDS and RDS Proxy";
  description = "Every RDS instance and RDS Proxy in the environment from CloudWatch: load, connections, memory, storage, I/O and replication, as Datadog's RDS integration showed them. Thresholds are the prod macro-db alerts'. Query-level views are the Postgres dashboards.";
  rows = [
    {
      title = "Load";
      panels = [
        (byDb {
          title = "CPU";
          description = "CPUUtilization. The macro-db-prod alert warns at 70% and fires at 85%.";
          metric = "CPUUtilization";
          stat = "Average";
          unit = "percent";
          max = 100;
          thresholds = aws.warnCrit 70 85;
        })
        (byDb {
          title = "Database load per vCPU";
          description = "DBLoadRelativeToNumVCPUs: average active sessions per vCPU (Performance Insights). Above 1 sessions queue for CPU or I/O; the alert warns at 2 and fires at 4.";
          metric = "DBLoadRelativeToNumVCPUs";
          stat = "Average";
          thresholds = aws.warnCrit 2 4;
        })
        (byDb {
          title = "Connections";
          description = "DatabaseConnections Maximum. The macro-db-prod alert warns at 1700 and fires at 2200; the replica at 550 and 700.";
          metric = "DatabaseConnections";
          stat = "Sum";
          per = "minute";
          unit = "short";
        })
        (byDb {
          title = "Active sessions, CPU";
          description = "DBLoadCPU: sessions running on CPU.";
          metric = "DBLoadCPU";
          stat = "Average";
        })
        (byDb {
          title = "Active sessions, waiting";
          description = "DBLoadNonCPU: sessions waiting on I/O, locks or the network.";
          metric = "DBLoadNonCPU";
          stat = "Average";
        })
        (byDb {
          title = "Replica lag";
          description = "ReplicaLag Maximum on read replicas. The replica alert warns at 60s and fires at 300s.";
          metric = "ReplicaLag";
          stat = "Maximum";
          unit = "s";
          thresholds = aws.warnCrit 60 300;
        })
      ];
    }
    {
      title = "Memory and storage";
      panels = [
        (byDb {
          title = "Freeable memory";
          description = "FreeableMemory Minimum. The macro-db-prod alert warns below 2 GB and fires below 1 GB.";
          metric = "FreeableMemory";
          stat = "Minimum";
          unit = "bytes";
        })
        (byDb {
          title = "Swap used";
          description = "SwapUsage Maximum. The alert warns at 2 GB and fires at 5 GB.";
          metric = "SwapUsage";
          stat = "Maximum";
          unit = "bytes";
        })
        (byDb {
          title = "Free storage";
          description = "FreeStorageSpace Minimum. The macro-db-prod alert warns below 1.5 TB and fires below 1 TB.";
          metric = "FreeStorageSpace";
          stat = "Minimum";
          unit = "bytes";
        })
        (byDb {
          title = "Transaction log disk";
          description = "TransactionLogsDiskUsage Maximum: WAL kept on disk, mostly for replication slots.";
          metric = "TransactionLogsDiskUsage";
          stat = "Maximum";
          unit = "bytes";
        })
        (byDb {
          title = "Oldest replication slot lag";
          description = "OldestReplicationSlotLag Maximum: WAL the slowest replication slot hasn't consumed. Growth without end fills the disk.";
          metric = "OldestReplicationSlotLag";
          stat = "Maximum";
          unit = "bytes";
        })
        (byDb {
          title = "Transaction IDs used";
          description = "MaximumUsedTransactionIDs: distance to transaction ID wraparound (2^31). Autovacuum keeps it low.";
          metric = "MaximumUsedTransactionIDs";
          stat = "Maximum";
        })
      ];
    }
    {
      title = "I/O";
      panels = [
        (byDb {
          title = "Read latency";
          description = "ReadLatency Average. The alert warns at 5 ms and fires at 10 ms.";
          metric = "ReadLatency";
          stat = "Average";
          unit = "s";
          thresholds = aws.warnCrit 0.005 0.01;
        })
        (byDb {
          title = "Write latency";
          description = "WriteLatency Average.";
          metric = "WriteLatency";
          stat = "Average";
          unit = "s";
        })
        (byDb {
          title = "Disk queue depth";
          description = "DiskQueueDepth: I/O requests waiting for the volume.";
          metric = "DiskQueueDepth";
          stat = "Average";
        })
        (byDb {
          title = "Read IOPS";
          description = "ReadIOPS.";
          metric = "ReadIOPS";
          stat = "Average";
          unit = "iops";
        })
        (byDb {
          title = "Write IOPS";
          description = "WriteIOPS.";
          metric = "WriteIOPS";
          stat = "Average";
          unit = "iops";
        })
        (byDb {
          title = "I/O burst balance";
          description = "EBSIOBalance% Minimum: the instance's EBS I/O burst credits. The alert warns below 70% and fires below 40%.";
          metric = "EBSIOBalance%";
          stat = "Minimum";
          unit = "percent";
          max = 100;
        })
        (byDb {
          title = "Read throughput";
          description = "ReadThroughput.";
          metric = "ReadThroughput";
          stat = "Average";
          unit = "Bps";
        })
        (byDb {
          title = "Write throughput";
          description = "WriteThroughput.";
          metric = "WriteThroughput";
          stat = "Average";
          unit = "Bps";
        })
        (byDb {
          title = "Network received";
          description = "NetworkReceiveThroughput.";
          metric = "NetworkReceiveThroughput";
          stat = "Average";
          unit = "Bps";
        })
      ];
    }
    {
      title = "RDS Proxy";
      panels = [
        (byProxy {
          title = "Client connections";
          description = "ClientConnections: connections from the services to the proxy. Each proxy node reports its own, so this sums them per minute.";
          metric = "ClientConnections";
          stat = "Sum";
          per = "minute";
          unit = "short";
        })
        (byProxy {
          title = "Database connections";
          description = "DatabaseConnections: connections from the proxy to the database, summed over the proxy's nodes per minute.";
          metric = "DatabaseConnections";
          stat = "Sum";
          per = "minute";
          unit = "short";
        })
        (byProxy {
          title = "Connections borrowed";
          description = "DatabaseConnectionsCurrentlyBorrowed: database connections serving a client, summed over the proxy's nodes per minute.";
          metric = "DatabaseConnectionsCurrentlyBorrowed";
          stat = "Sum";
          per = "minute";
          unit = "short";
        })
        (byProxy {
          title = "Borrow latency";
          description = "DatabaseConnectionsBorrowLatency p99: how long a client waits for a database connection. Rises when the pool is exhausted.";
          metric = "DatabaseConnectionsBorrowLatency";
          stat = "p99";
          unit = "µs";
        })
        (byProxy {
          title = "Query response time";
          description = "QueryDatabaseResponseLatency p99: the database's time to answer a query sent through the proxy.";
          metric = "QueryDatabaseResponseLatency";
          stat = "p99";
          unit = "µs";
        })
        (byProxy {
          title = "Session-pinned connections";
          description = "DatabaseConnectionsCurrentlySessionPinned: connections the proxy can't share because a client changed session state, summed over the proxy's nodes per minute.";
          metric = "DatabaseConnectionsCurrentlySessionPinned";
          stat = "Sum";
          per = "minute";
          unit = "short";
        })
        (byProxy {
          title = "Queries";
          description = "QueryRequests per second.";
          metric = "QueryRequests";
          stat = "Sum";
          per = "second";
        })
        (byProxy {
          title = "New client connections";
          description = "ClientConnectionsReceived per minute.";
          metric = "ClientConnectionsReceived";
          stat = "Sum";
          per = "minute";
        })
        (panel {
          title = "Target availability";
          description = "AvailabilityPercentage Minimum per proxy target group and role: the share of time the proxy could reach the database.";
          schema = "AWS/RDS,ProxyName,TargetGroup,TargetRole";
          metric = "AvailabilityPercentage";
          stat = "Minimum";
          label = "${dim "ProxyName"} ${dim "TargetRole"}";
          unit = "percent";
        })
      ];
    }
  ];
}
