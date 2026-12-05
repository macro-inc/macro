# The Email Focus rollout's go/stop numbers, shared by the rules in
# alerting.nix and the panels in email-focus-dashboard.nix so a rule and its
# graph cannot drift apart.
#
# The worker publishes the metrics to CloudWatch as `Macro/EmailFocus`, by
# `Environment` (services/email_focus_service/src/metrics.rs), once a minute;
# every counter goes out each minute, 0 when idle. An input can read another
# namespace instead, with its own `namespace` and `dimensions` (a function of
# the environment): the lag check reads MSK's. Each check becomes a
# critical and a warning rule (`<uid>-crit`, `<uid>-warn`; a check without
# `warning` only the critical one) in the "Email Focus" group and one panel. The rules notify through GoAlert and never page: they
# tell whoever runs the rollout to hold the next step. There are no Datadog
# copies; Grafana is where the rollout is watched.
#
# A check reads its `inputs` over its last `window` seconds, one value each,
# and combines them:
# - A rule queries each input on its own (Grafana sends each alert query to
#   CloudWatch separately, so CloudWatch metric math can't refer across them),
#   reduces it, and computes `value`, a Grafana math expression over `$<id>`.
#   Each query's period is the window and its range a minute shorter, so
#   CloudWatch returns one datapoint covering the window: a longer range would
#   add a partial bucket for the current minute.
# - A window with no datapoints (a percentile with no samples, or a sample
#   not yet published) gives no value and fires nothing, except the critical
#   rule of a check with `noData = "Alerting"`. A check's optional `floor`, a
#   math expression over its inputs, must hold too for either rule to fire.
# - A panel draws `expression`, the same value in CloudWatch metric math over
#   the inputs' ids, one point per window. A one-input check draws the input.
let
  namespace = "Macro/EmailFocus";

  # One metric over `period` seconds, the worker's unless the input names
  # another namespace. `id` names it in expressions, and starts lower case as
  # CloudWatch requires.
  query =
    env: period:
    {
      id,
      metricName,
      statistic,
      ...
    }@input:
    {
      refId = id;
      inherit
        id
        metricName
        statistic
        ;
      namespace = input.namespace or namespace;
      region = "us-east-1";
      dimensions = if input ? dimensions then input.dimensions env else { Environment = [ env ]; };
      period = toString period;
      matchExact = true;
      metricQueryType = 0;
      metricEditorMode = 0;
      queryMode = "Metrics";
    };

  # The CloudWatch queries a panel draws for `check` in `env`.
  panelQueries =
    env: check:
    if check ? expression then
      map (input: query env check.window input // { hide = true; }) check.inputs
      ++ [
        {
          refId = "A";
          id = "value";
          inherit (check) expression;
          # Grafana's CloudWatch queries carry a statistic even for math.
          statistic = "Sum";
          region = "us-east-1";
          period = toString check.window;
          metricQueryType = 0;
          metricEditorMode = 1;
          queryMode = "Metrics";
        }
      ]
    else
      [ (query env check.window (builtins.head check.inputs) // { refId = "A"; }) ];

  # A worker metric for a context panel, every `period` seconds.
  metric =
    env: metricName: statistic: period:
    query env period {
      id = "a";
      inherit metricName statistic;
    }
    // {
      refId = "A";
    };

  checks = [
    {
      panelId = 1;
      uid = "email-focus-cost";
      title = "Email Focus cost per enrolled inbox per day";
      unit = "currencyUSD";
      window = 86400;
      firesWhen = "above";
      warning = 0.02;
      critical = 0.03;
      inputs = [
        {
          id = "jev";
          metricName = "JevCostUsd";
          statistic = "Sum";
        }
        {
          id = "due";
          metricName = "DueDateCostUsd";
          statistic = "Sum";
        }
        {
          id = "enrolled";
          metricName = "EnrolledInboxes";
          statistic = "Maximum";
        }
      ];
      value = "($jev + $due) / ($enrolled + ($enrolled == 0))";
      expression = "(jev + due) / IF(enrolled > 0, enrolled, 1)";
      description = "Jev and the due date cost {{ humanize $values.B.Value }} dollars per enrolled inbox over the last day. The go/stop number is at most 0.03. The day a rollout step's inboxes are backfilled costs more.";
    }
    {
      panelId = 2;
      uid = "email-focus-classifier-failures";
      title = "Email Focus classifier unavailable or rejecting";
      unit = "percent";
      window = 3600;
      firesWhen = "above";
      warning = 0.5;
      critical = 1;
      inputs = [
        {
          id = "unavailable";
          metricName = "ClassifierUnavailable";
          statistic = "Sum";
        }
        {
          id = "rejected";
          metricName = "ClassifierRejected";
          statistic = "Sum";
        }
        {
          id = "calls";
          metricName = "ClassifierCalls";
          statistic = "Sum";
        }
      ];
      value = "100 * ($unavailable + $rejected) / ($calls + ($calls == 0))";
      # One failed call in a quiet hour reads as 100%.
      floor = "$unavailable + $rejected >= 2";
      expression = "IF(calls > 0, 100 * (unavailable + rejected) / calls, 0)";
      description = "{{ humanize $values.B.Value }}% of classifier calls in the last hour found it unavailable or were rejected. The go/stop number is under 1%; the rules page only from 2 failures in the hour. Unavailable threads are retried by the next sweep.";
    }
    {
      panelId = 3;
      uid = "email-focus-due-date-failures";
      title = "Email Focus due dates failing";
      unit = "percent";
      window = 3600;
      firesWhen = "above";
      warning = 2.5;
      critical = 5;
      inputs = [
        {
          id = "failures";
          metricName = "DueDateFailures";
          statistic = "Sum";
        }
        {
          id = "calls";
          metricName = "DueDateCalls";
          statistic = "Sum";
        }
      ];
      value = "100 * $failures / ($calls + ($calls == 0))";
      # One failed ask in a quiet hour reads as 100%.
      floor = "$failures >= 2";
      expression = "IF(calls > 0, 100 * failures / calls, 0)";
      description = "{{ humanize $values.B.Value }}% of due date asks to the agent harness failed or timed out in the last hour. The go/stop number is under 5%; the rules page only from 2 failures in the hour. A thread whose ask failed is stored without a date.";
    }
    {
      panelId = 4;
      uid = "email-focus-event-to-classified";
      title = "Email Focus mail waiting to be classified (p95)";
      unit = "s";
      window = 900;
      firesWhen = "above";
      warning = 60;
      critical = 120;
      inputs = [
        {
          id = "wait";
          metricName = "EventToClassifiedSeconds";
          statistic = "p95";
        }
      ];
      value = "$wait";
      description = "The 95th percentile from an email event to its thread's classification was {{ humanize $values.B.Value }} s over 15 minutes. The go/stop number is under 2 minutes.";
    }
    {
      panelId = 5;
      uid = "email-focus-sweep-duration";
      title = "Email Focus sweep running long";
      unit = "s";
      window = 7200;
      firesWhen = "above";
      warning = 900;
      critical = 1800;
      inputs = [
        {
          id = "sweep";
          metricName = "SweepSeconds";
          statistic = "Maximum";
        }
      ];
      value = "$sweep";
      description = "A sweep in the last 2 hours took {{ humanize $values.B.Value }} s. The go/stop number is under 30 minutes; sweeps run hourly.";
    }
    {
      panelId = 6;
      uid = "email-focus-sweep-failures";
      title = "Email Focus sweeps failing";
      unit = "short";
      window = 7200;
      firesWhen = "above";
      warning = 0;
      critical = 1;
      inputs = [
        {
          id = "failures";
          metricName = "SweepFailures";
          statistic = "Sum";
        }
      ];
      value = "$failures";
      description = "{{ humanize $values.B.Value }} sweeps failed or left out an inbox they couldn't read in the last 2 hours. The go/stop number is 0: no failed sweeps and no left-out inboxes.";
    }
    {
      panelId = 7;
      uid = "email-focus-backfill-time";
      title = "Email Focus new inbox backfill time (p95)";
      unit = "s";
      window = 3600;
      firesWhen = "above";
      warning = 600;
      critical = 900;
      inputs = [
        {
          id = "filled";
          metricName = "BackfillFilledSeconds";
          statistic = "p95";
        }
      ];
      value = "$filled";
      description = "The 95th percentile from an inbox joining the rollout to its whole window filled was {{ humanize $values.B.Value }} s over the last hour. The go/stop number is under 15 minutes. Inboxes the worker finds at its start are not timed.";
    }
    {
      panelId = 8;
      uid = "email-focus-stale-threads";
      title = "Email Focus stale-thread read slow (p95)";
      unit = "s";
      window = 3600;
      firesWhen = "above";
      warning = 0.3;
      critical = 0.5;
      inputs = [
        {
          id = "read";
          metricName = "StaleThreadsSeconds";
          statistic = "p95";
        }
      ];
      value = "$read";
      description = "The 95th percentile of one stale-thread page read was {{ humanize $values.B.Value }} s over the last hour. The go/stop number is under 500 ms; a slower read means the sweep and backfill load MacroDB.";
    }
    {
      panelId = 9;
      uid = "email-focus-restarts";
      title = "Email Focus worker restarting";
      unit = "short";
      window = 1800;
      firesWhen = "above";
      warning = 2;
      critical = 3;
      inputs = [
        {
          id = "starts";
          metricName = "WorkerStarts";
          statistic = "Sum";
        }
      ];
      value = "$starts";
      # No data is the heartbeat check's (below): here it rendered as
      # "started NaN times".
      description = "The worker started {{ humanize $values.B.Value }} times in 30 minutes: a crash loop. A deploy starts it once or twice.";
    }
    {
      panelId = 11;
      uid = "email-focus-heartbeat";
      title = "Email Focus worker not publishing";
      unit = "short";
      window = 1800;
      firesWhen = "below";
      # Critical only: a worker either publishes or it doesn't.
      critical = 1;
      inputs = [
        {
          id = "published";
          metricName = "WorkerStarts";
          statistic = "SampleCount";
        }
      ];
      value = "$published";
      # Every counter goes out each minute, 0 when idle, so no samples for 30
      # minutes is a worker that stopped publishing.
      noData = "Alerting";
      description = "No Email Focus metrics received for 30 minutes: the worker is down, stuck, or can't reach CloudWatch. Check the email-focus-worker ECS service's tasks and stopped-task reasons, then the worker's last logs for its metrics publisher.";
    }
    {
      panelId = 10;
      uid = "email-focus-consumer-lag";
      title = "Email Focus falling behind on new mail";
      unit = "short";
      # The lowest lag over 10 minutes: a stall or a slow consumer holds it
      # up, a burst or a deploy's restart drains within minutes. From Nov 16
      # to Dec 1 2026 the lowest 10-minute lag outside the Nov 30 stall never
      # passed 6; a 5-minute one reached 14,079 in a burst.
      window = 600;
      firesWhen = "above";
      warning = 1000;
      critical = 10000;
      inputs = [
        {
          id = "lag";
          namespace = "AWS/Kafka";
          metricName = "SumOffsetLag";
          statistic = "Minimum";
          dimensions = env: {
            "Cluster Name" = [ "${env}-macro-event-kafka-cluster" ];
            "Consumer Group" = [ "email-focus" ];
            Topic = [ "macro.email" ];
          };
        }
      ];
      value = "$lag";
      # MSK reports a group's lag only while the group is stable or empty.
      # Over those 15 days its longest gap was 2 minutes, except the 22
      # minutes from 22:28 UTC Nov 30, right after the consumer stopped.
      noData = "Alerting";
      description = "The email-focus consumer group stayed at least {{ humanize $values.B.Value }} events behind on macro.email for 10 minutes: its consumer has stopped reading or can't keep up, and new mail waits to be classified until it catches up. At the usual rate 10,000 events are about a minute of mail. With no value, MSK has reported no lag for the group for 10 minutes: it keeps rebalancing (the worker is restarting or stuck joining), or MSK stopped reporting.";
    }
  ];
in
{
  inherit
    query
    panelQueries
    metric
    checks
    ;
  dashboardUid = "email-focus-rollout";
  runbook = "email-focus.md";
}
