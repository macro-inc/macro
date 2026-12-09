# infra/stacks/monitoring/monitors/dynamodb.ts
{ lib, q, ... }:
let
  # Tables with global secondary indexes (`aws dynamodb describe-table`), and
  # how many each has. Datadog's `avg:… by {tablename}` averages a table's
  # own series with its indexes', so a table with k indexes reads
  # (table + indexes) / (k + 1).
  indexed = {
    "bulk-upload-dev" = 1;
    "bulk-upload-prod" = 1;
    "bulk-upload-test" = 1;
    "config_table_prod-a0b676c0-433b-11f1-9c26-123e6f8cc0c5" = 1;
    "connection-gateway-table-dev-f2b369a" = 1;
    "connection-gateway-table-local" = 1;
    "connection-gateway-table-prod-b7d67f7" = 1;
    "frecency" = 1;
    "frecency-dev" = 1;
    "frecency-prod" = 1;
    "gitai-service-index-dev" = 1;
    "job-submission-table-dev" = 1;
    "job-submission-table-prod" = 1;
    "macroai-llm-table-dev-efb3e6f" = 1;
    "macroai-llm-table-prod-c64876d" = 1;
    "static-file-metadata-dev" = 1;
    "static-file-metadata-prod" = 1;
  };
  # The listed tables by their index count.
  byCount = lib.groupBy (table: toString indexed.${table}) (builtins.attrNames indexed);
  capacity =
    {
      monitor,
      datadogId,
      what,
      metricName,
      critical,
      warning,
      # Tables Datadog's query leaves out (`tablename NOT IN (…)`).
      excluded ? [ ],
    }:
    let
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
        noData = "KeepLast";
        inherit critical warning;
      };
      # Each listed table with `count` indexes: its own series, and its
      # indexes' summed, both labelled with the table.
      withIndexes =
        count: listed:
        let
          tables = builtins.filter (table: !builtins.elem table excluded) listed;
          notExcluded =
            lib.optionalString (excluded != [ ])
              " WHERE ${lib.concatMapStringsSep " AND " (table: "TableName != '${table}'") excluded}";
        in
        common
        // {
          part = "tables with ${if count == "1" then "an index" else "${count} indexes"}";
          inputs = [
            {
              id = "tables";
              reducer = "sum";
              query = q.cloudwatchMath {
                expression = "SEARCH('{AWS/DynamoDB,TableName} MetricName=\"${metricName}\" (${
                  lib.concatMapStringsSep " OR " (table: "TableName=\"${table}\"") tables
                })', 'Sum', 60)";
                label = "\${PROP('Dim.TableName')}";
              };
            }
            {
              id = "indexes";
              reducer = "sum";
              query = q.metricsInsights {
                sql = ''SELECT SUM(${metricName}) FROM SCHEMA("AWS/DynamoDB", TableName, GlobalSecondaryIndexName)${notExcluded} GROUP BY TableName'';
              };
            }
          ];
          value = "($tables + $indexes) / ${toString (lib.toInt count + 1)} / 3600";
          translation = "${what} per second over the hour, per table listed in dynamodb.nix with ${
            if count == "1" then "an index" else "${count} indexes"
          }${
            lib.optionalString (
              excluded != [ ]
            ) " except ${lib.concatStringsSep " and " excluded}, which Datadog's query leaves out"
          }: Datadog averages a table's series with its indexes', so these read (table + indexes) / ${toString (lib.toInt count + 1)}. CloudWatch's minute sums over the hour / 3600 give Datadog's per-second units. A listed table that loses its index has no `indexes` series and drops out of both parts until the list is updated (an index reports every minute, zeros included, while it exists); one that gains another is still divided by ${toString (lib.toInt count + 1)}, above Datadog's value, until its count is updated.";
        };
    in
    lib.mapAttrsToList withIndexes byCount
    ++ [
      (
        common
        // {
          part = "tables without an index";
          inputs = [
            {
              id = "tables";
              reducer = "sum";
              query = q.metricsInsights {
                sql = ''SELECT SUM(${metricName}) FROM SCHEMA("AWS/DynamoDB", TableName) WHERE ${
                  lib.concatMapStringsSep " AND " (table: "TableName != '${table}'") (builtins.attrNames indexed)
                } GROUP BY TableName'';
              };
            }
          ];
          value = "$tables / 3600";
          translation = "${what} per second over the hour, per table not listed in dynamodb.nix as having an index, every other table as Datadog's `{*}`. A table that gains an index reads its own series alone here, not Datadog's average of it with the index, until it is listed; the two parts never both hold a table.";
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
      # On-demand tables: consumed reads have no provisioned limit to
      # approach, and the gateway's ordinary traffic crossed 40/60 unthrottled.
      excluded = [
        "connection-gateway-table-prod-b7d67f7"
        "connection-gateway-table-dev-f2b369a"
      ];
    };
}
