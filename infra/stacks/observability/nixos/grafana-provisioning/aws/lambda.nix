# Lambda functions: Datadog's Lambda integration views, per function, and the
# account's concurrency.
{ lib, aws }:
let
  inherit (aws) panel dim search;
  fn = "AWS/Lambda,FunctionName";
  byFn =
    args:
    panel (
      {
        schema = fn;
        label = dim "FunctionName";
      }
      // args
    );
  account =
    args:
    panel (
      {
        schema = "AWS/Lambda";
        env = false;
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-lambda";
  title = "AWS Lambda";
  description = "Every Lambda function in the environment from CloudWatch: invocations, errors, throttles, duration and concurrency, as Datadog's Lambda integration showed them, plus the account's concurrency headroom.";
  rows = [
    {
      title = "Functions";
      panels = [
        (byFn {
          title = "Invocations";
          description = "Invocations per minute.";
          metric = "Invocations";
          stat = "Sum";
          per = "minute";
        })
        (byFn {
          title = "Errors";
          description = "Errors per minute: invocations that ended in a function error (an exception, a timeout, out of memory).";
          metric = "Errors";
          stat = "Sum";
          per = "minute";
        })
        (aws.timeseries {
          title = "Errors, share of invocations";
          description = "Errors over Invocations, per function. Functions without errors in the range don't appear.";
          unit = "percent";
          min = 0;
          transformations = [ (aws.renameByRegex "^[A-Z] (.*)$" "$1") ];
          targets = [
            (search {
              schema = fn;
              metric = "Errors";
              stat = "Sum";
              label = dim "FunctionName";
              refId = "A";
              hide = true;
            })
            (search {
              schema = fn;
              metric = "Invocations";
              stat = "Sum";
              label = dim "FunctionName";
              refId = "B";
              hide = true;
            })
            (aws.math "C" "$A / $B * 100")
          ];
        })
        (byFn {
          title = "Duration p99";
          description = "Duration p99. Compare with the function's timeout.";
          metric = "Duration";
          stat = "p99";
          unit = "ms";
        })
        (byFn {
          title = "Duration p50";
          description = "Duration p50.";
          metric = "Duration";
          stat = "p50";
          unit = "ms";
        })
        (byFn {
          title = "Throttles";
          description = "Throttles per minute: invocations refused for lack of concurrency.";
          metric = "Throttles";
          stat = "Sum";
          per = "minute";
        })
        (byFn {
          title = "Concurrent executions";
          description = "ConcurrentExecutions Maximum per function.";
          metric = "ConcurrentExecutions";
          stat = "Maximum";
        })
        (byFn {
          title = "Async events dropped";
          description = "AsyncEventsDropped per minute: asynchronous events dropped after retries or age, without a destination to catch them.";
          metric = "AsyncEventsDropped";
          stat = "Sum";
          per = "minute";
        })
        (byFn {
          title = "Async event age";
          description = "AsyncEventAge Maximum: how long asynchronous events waited in Lambda's queue before running.";
          metric = "AsyncEventAge";
          stat = "Maximum";
          unit = "ms";
        })
      ];
    }
    {
      title = "Account (us-east-1, all environments)";
      collapsed = true;
      panels = [
        (account {
          title = "Concurrent executions";
          description = "ConcurrentExecutions Maximum across the account, against its concurrency limit.";
          metric = "ConcurrentExecutions";
          stat = "Maximum";
          label = "concurrent executions";
        })
        (account {
          title = "Unreserved concurrency in use";
          description = "UnreservedConcurrentExecutions Maximum: executions of functions without reserved concurrency.";
          metric = "UnreservedConcurrentExecutions";
          stat = "Maximum";
          label = "unreserved";
        })
        (account {
          title = "Claimed concurrency";
          description = "ClaimedAccountConcurrency Maximum: reserved plus provisioned plus unreserved in use. Throttling starts when it reaches the account limit.";
          metric = "ClaimedAccountConcurrency";
          stat = "Maximum";
          label = "claimed";
        })
      ];
    }
  ];
}
