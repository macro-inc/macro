# ECS task stops to Loki: an EventBridge rule in production's region sends
# every "ECS Task State Change" event whose task has stopped to a log group,
# which subscribes to the Firehose stream (modules/firehose.nix). Each event
# keeps the task's cluster, group (service), stopCode, stoppedReason and its
# containers' exit codes and reasons: what Datadog's ECS events showed and
# CloudWatch metrics don't carry. Grafana reads them from Loki
# (service_name="aws-events-ecs-task-stopped").
{ lib, settings, ... }:
let
  inherit (lib.tf) ref;
  ev = settings.ecsEvents;
  provider = "aws.production";
  logGroupArn = ref "aws_cloudwatch_log_group.ecs_task_stopped.arn";
in
{
  resource = {
    aws_cloudwatch_log_group.ecs_task_stopped = {
      inherit provider;
      name = ev.logGroup;
      retention_in_days = ev.retentionDays;
    };

    # EventBridge writes to a log group only when the group's resource policy
    # lets it.
    aws_cloudwatch_log_resource_policy.ecs_task_stopped = {
      inherit provider;
      policy_name = "observability-k8s-ecs-task-stopped";
      policy_document = builtins.toJSON {
        Version = "2012-10-17";
        Statement = [
          {
            Effect = "Allow";
            Principal.Service = [
              "events.amazonaws.com"
              "delivery.logs.amazonaws.com"
            ];
            Action = [
              "logs:CreateLogStream"
              "logs:PutLogEvents"
            ];
            Resource = "${logGroupArn}:*";
          }
        ];
      };
    };

    aws_cloudwatch_event_rule.ecs_task_stopped = {
      inherit provider;
      name = "observability-k8s-ecs-task-stopped";
      description = "ECS tasks that stopped, to the observability cluster's Loki.";
      event_pattern = builtins.toJSON {
        source = [ "aws.ecs" ];
        detail-type = [ "ECS Task State Change" ];
        detail.lastStatus = [ "STOPPED" ];
      };
    };

    aws_cloudwatch_event_target.ecs_task_stopped = {
      inherit provider;
      rule = ref "aws_cloudwatch_event_rule.ecs_task_stopped.name";
      arn = logGroupArn;
      depends_on = [ "aws_cloudwatch_log_resource_policy.ecs_task_stopped" ];
    };

    aws_cloudwatch_log_subscription_filter.ecs_task_stopped = {
      inherit provider;
      name = "observability-k8s-firehose";
      log_group_name = ref "aws_cloudwatch_log_group.ecs_task_stopped.name";
      filter_pattern = "";
      destination_arn = ref "aws_kinesis_firehose_delivery_stream.cloudwatch_logs.arn";
      role_arn = ref "aws_iam_role.cloudwatch_to_firehose.arn";
      depends_on = [ "aws_iam_role_policy.cloudwatch_to_firehose" ];
    };
  };
}
