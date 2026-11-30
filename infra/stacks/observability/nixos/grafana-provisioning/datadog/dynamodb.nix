# infra/stacks/monitoring/monitors/dynamodb.ts
{ lib, q, ... }:
let
  # Tables with a global secondary index (`aws dynamodb describe-table`), each
  # with one. Datadog's `avg:… by {tablename}` averages a table's own series
  # with its index's, so these tables read (table + index) / 2.
  indexed = [
    "bulk-upload-dev"
    "bulk-upload-prod"
    "bulk-upload-test"
    "config_table_prod-a0b676c0-433b-11f1-9c26-123e6f8cc0c5"
    "connection-gateway-table-dev-f2b369a"
    "connection-gateway-table-local"
    "connection-gateway-table-prod-b7d67f7"
    "frecency"
    "frecency-dev"
    "frecency-prod"
    "gitai-service-index-dev"
    "job-submission-table-dev"
    "job-submission-table-prod"
    "macroai-llm-table-dev-efb3e6f"
    "macroai-llm-table-prod-c64876d"
    "static-file-metadata-dev"
    "static-file-metadata-prod"
  ];
  capacity =
    {
      monitor,
      datadogId,
      what,
      metricName,
      critical,
      warning,
    }:
    let
      tables = where: {
        id = "tables";
        reducer = "sum";
        query = q.metricsInsights {
          sql = ''SELECT SUM(${metricName}) FROM SCHEMA("AWS/DynamoDB", TableName)${where} GROUP BY TableName'';
        };
      };
      common = {
        inherit monitor datadogId;
        route = "notify";
        name = "Dynamodb ${metricName} High for {{tablename.name}}";
        environment = "prod";
        service = "dynamodb";
        tagLabels.tablename = "Series";
        window = 3600;
        delay = 900;
        interval = "5m";
        comparator = ">";
        inherit critical warning;
      };
    in
    [
      (
        common
        // {
          part = "tables with an index";
          inputs = [
            (tables "")
            {
              id = "indexes";
              reducer = "sum";
              query = q.metricsInsights {
                sql = ''SELECT SUM(${metricName}) FROM SCHEMA("AWS/DynamoDB", TableName, GlobalSecondaryIndexName) GROUP BY TableName'';
              };
            }
          ];
          # Joined on the table: a table without an index has no `indexes`
          # series and drops out here.
          value = "($tables + $indexes) / 2 / 3600";
          translation = "${what} per second over the hour, per table, every table as Datadog's `{*}`. Datadog averages a table's series with its index's, so a table with an index reads (table + index) / 2; the tables without one are the other part. CloudWatch's minute sums over the hour / 3600 give Datadog's per-second units.";
        }
      )
      (
        common
        // {
          part = "tables without an index";
          inputs = [
            (tables " WHERE ${lib.concatMapStringsSep " AND " (table: "TableName != '${table}'") indexed}")
          ];
          value = "$tables / 3600";
          translation = "${what} per second over the hour, per table without an index. The indexed tables are listed in dynamodb.nix: a table that gains an index later reads here undivided until it is listed.";
        }
      )
    ];
in
{
  source = "monitors/dynamodb.ts";
  interval = "1m";
  monitors =
    capacity {
      monitor = "dynamodb-write-capacity";
      datadogId = 16917541;
      what = "Write capacity units consumed";
      metricName = "ConsumedWriteCapacityUnits";
      critical = 500;
      warning = 300;
    }
    ++ capacity {
      monitor = "dynamodb-read-capacity";
      datadogId = 16917574;
      what = "Read capacity units consumed";
      metricName = "ConsumedReadCapacityUnits";
      critical = 60;
      warning = 40;
    };
}
