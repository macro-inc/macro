# DynamoDB tables: Datadog's DynamoDB integration views, per table.
{ lib, aws }:
let
  inherit (aws) panel dim;
  byTable =
    args:
    panel (
      {
        schema = "AWS/DynamoDB,TableName";
        label = dim "TableName";
      }
      // args
    );
  byOperation =
    args:
    panel (
      {
        schema = "AWS/DynamoDB,Operation,TableName";
        label = "${dim "TableName"} ${dim "Operation"}";
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-dynamodb";
  title = "AWS DynamoDB";
  description = "Every DynamoDB table in the environment from CloudWatch: capacity consumed, throttles, errors and latency per operation, as Datadog's DynamoDB integration showed them. Throttle and error series exist only once one has happened.";
  rows = [
    {
      title = "Tables";
      panels = [
        (byTable {
          title = "Read capacity consumed";
          description = "ConsumedReadCapacityUnits per second. Datadog warned at 40 and alerted at 60 per table.";
          metric = "ConsumedReadCapacityUnits";
          stat = "Sum";
          per = "second";
          unit = "short";
        })
        (byTable {
          title = "Write capacity consumed";
          description = "ConsumedWriteCapacityUnits per second. Datadog warned at 300 and alerted at 500 per table.";
          metric = "ConsumedWriteCapacityUnits";
          stat = "Sum";
          per = "second";
          unit = "short";
        })
        (byOperation {
          title = "Throttled requests";
          description = "ThrottledRequests per minute, per table and operation: requests refused for exceeding capacity.";
          metric = "ThrottledRequests";
          stat = "Sum";
          per = "minute";
        })
        (byOperation {
          title = "Latency";
          description = "SuccessfulRequestLatency Average per table and operation, as DynamoDB measures it (no network).";
          metric = "SuccessfulRequestLatency";
          stat = "Average";
          unit = "ms";
        })
        (byOperation {
          title = "System errors";
          description = "SystemErrors per minute: HTTP 500s from DynamoDB.";
          metric = "SystemErrors";
          stat = "Sum";
          per = "minute";
        })
        (byTable {
          title = "Conditional check failures";
          description = "ConditionalCheckFailedRequests per minute: writes whose condition didn't hold (often expected: optimistic locking, dedup).";
          metric = "ConditionalCheckFailedRequests";
          stat = "Sum";
          per = "minute";
        })
      ];
    }
    {
      title = "Items and capacity";
      collapsed = true;
      panels = [
        (byOperation {
          title = "Items returned";
          description = "ReturnedItemCount per minute per Query and Scan.";
          metric = "ReturnedItemCount";
          stat = "Sum";
          per = "minute";
        })
        (byTable {
          title = "Read throttle events";
          description = "ReadThrottleEvents per minute.";
          metric = "ReadThrottleEvents";
          stat = "Sum";
          per = "minute";
        })
        (byTable {
          title = "Write throttle events";
          description = "WriteThrottleEvents per minute.";
          metric = "WriteThrottleEvents";
          stat = "Sum";
          per = "minute";
        })
        (byTable {
          title = "TTL deletions";
          description = "TimeToLiveDeletedItemCount per minute.";
          metric = "TimeToLiveDeletedItemCount";
          stat = "Sum";
          per = "minute";
        })
        (panel {
          title = "User errors (account)";
          description = "UserErrors per minute across the account and region: 400s for bad requests, all tables and environments.";
          schema = "AWS/DynamoDB";
          env = false;
          metric = "UserErrors";
          stat = "Sum";
          per = "minute";
          label = "user errors";
        })
      ];
    }
  ];
}
