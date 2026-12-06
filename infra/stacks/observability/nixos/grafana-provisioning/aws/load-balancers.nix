# Load balancers: Datadog's ELB integration views, per target group (one per
# service behind the gateway ALBs) and per load balancer.
{ lib, aws }:
let
  inherit (aws) panel dim search;
  alb = "AWS/ApplicationELB,LoadBalancer";
  tg = "AWS/ApplicationELB,LoadBalancer,TargetGroup";
  nlb = "AWS/NetworkELB,LoadBalancer";
  nlbTg = "AWS/NetworkELB,LoadBalancer,TargetGroup";
  # "targetgroup/prod-email-service-tg/749488f725379ace" -> "prod-email-service-tg"
  tgNames = [ (aws.renameByRegex "^(?:[A-Z] )?targetgroup/([^/]+)/.*$" "$1") ];
  # "app/prod-gateway-alb/8e99d35bdc70b1c9" -> "prod-gateway-alb"
  lbNames = [ (aws.renameByRegex "^(?:[A-Z] )?(?:app|net)/([^/]+)/.*$" "$1") ];
  byTg =
    args:
    panel (
      {
        schema = tg;
        label = dim "TargetGroup";
        transformations = tgNames;
      }
      // args
    );
  byLb =
    args:
    panel (
      {
        schema = alb;
        label = dim "LoadBalancer";
        transformations = lbNames;
      }
      // args
    );
  byNlb =
    args:
    panel (
      {
        schema = nlb;
        label = dim "LoadBalancer";
        transformations = lbNames;
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-load-balancers";
  title = "AWS load balancers";
  description = "Application and network load balancers from CloudWatch, per target group and per load balancer: what Datadog's ELB integration showed. Every service behind the gateway ALB is its own target group.";
  rows = [
    {
      title = "Target groups";
      panels = [
        (byTg {
          title = "Requests";
          description = "RequestCount per second, per target group.";
          metric = "RequestCount";
          stat = "Sum";
          per = "second";
          unit = "reqps";
        })
        (byTg {
          title = "Target 5xx";
          description = "HTTPCode_Target_5XX_Count per minute: 5xx responses the service itself returned.";
          metric = "HTTPCode_Target_5XX_Count";
          stat = "Sum";
          per = "minute";
        })
        (aws.timeseries {
          title = "Target 5xx, share of requests";
          description = "HTTPCode_Target_5XX_Count over RequestCount, per target group. Target groups with no 5xx in the range don't appear.";
          unit = "percent";
          min = 0;
          transformations = tgNames;
          targets = [
            (search {
              schema = tg;
              metric = "HTTPCode_Target_5XX_Count";
              stat = "Sum";
              label = dim "TargetGroup";
              refId = "A";
              hide = true;
            })
            (search {
              schema = tg;
              metric = "RequestCount";
              stat = "Sum";
              label = dim "TargetGroup";
              refId = "B";
              hide = true;
            })
            (aws.math "C" "$A / $B * 100")
          ];
        })
        (byTg {
          title = "Response time p99";
          description = "TargetResponseTime p99: from the load balancer sending the request to the target until the response headers start back.";
          metric = "TargetResponseTime";
          stat = "p99";
          unit = "s";
          thresholds = aws.warnCrit 1 3;
        })
        (byTg {
          title = "Response time p50";
          description = "TargetResponseTime p50.";
          metric = "TargetResponseTime";
          stat = "p50";
          unit = "s";
        })
        (byTg {
          title = "Target 4xx";
          description = "HTTPCode_Target_4XX_Count per minute.";
          metric = "HTTPCode_Target_4XX_Count";
          stat = "Sum";
          per = "minute";
        })
        (byTg {
          title = "Healthy targets";
          description = "HealthyHostCount Minimum: the fewest healthy targets in each period. Zero means the load balancer has nowhere to send requests.";
          metric = "HealthyHostCount";
          stat = "Minimum";
        })
        (byTg {
          title = "Unhealthy targets";
          description = "UnHealthyHostCount Maximum: targets failing health checks.";
          metric = "UnHealthyHostCount";
          stat = "Maximum";
        })
        (byTg {
          title = "Target connection errors";
          description = "TargetConnectionErrorCount per minute: connections the load balancer couldn't open to a target (task gone, port closed, security group).";
          metric = "TargetConnectionErrorCount";
          stat = "Sum";
          per = "minute";
        })
      ];
    }
    {
      title = "Application load balancers";
      panels = [
        (byLb {
          title = "Requests";
          description = "RequestCount per second, per load balancer.";
          metric = "RequestCount";
          stat = "Sum";
          per = "second";
          unit = "reqps";
        })
        (byLb {
          title = "Load balancer 5xx";
          description = "HTTPCode_ELB_5XX_Count per minute: 5xx the load balancer generated itself (502 no healthy target or a bad response, 503 no target group, 504 timeout).";
          metric = "HTTPCode_ELB_5XX_Count";
          stat = "Sum";
          per = "minute";
        })
        (byLb {
          title = "Load balancer 4xx";
          description = "HTTPCode_ELB_4XX_Count per minute: requests rejected before any target (bad requests, WAF blocks, unmatched rules).";
          metric = "HTTPCode_ELB_4XX_Count";
          stat = "Sum";
          per = "minute";
        })
        (byLb {
          title = "Active connections";
          description = "ActiveConnectionCount: concurrent client and target connections (the per-minute sum, averaged over the period).";
          metric = "ActiveConnectionCount";
          stat = "Sum";
          per = "minute";
          unit = "short";
        })
        (byLb {
          title = "New connections";
          description = "NewConnectionCount per second.";
          metric = "NewConnectionCount";
          stat = "Sum";
          per = "second";
        })
        (byLb {
          title = "Rejected connections";
          description = "RejectedConnectionCount per minute: refused because the load balancer reached its connection limit.";
          metric = "RejectedConnectionCount";
          stat = "Sum";
          per = "minute";
        })
        (byLb {
          title = "Processed bytes";
          description = "ProcessedBytes per second, both directions.";
          metric = "ProcessedBytes";
          stat = "Sum";
          per = "second";
          unit = "Bps";
        })
        (byLb {
          title = "Client TLS negotiation errors";
          description = "ClientTLSNegotiationErrorCount per minute.";
          metric = "ClientTLSNegotiationErrorCount";
          stat = "Sum";
          per = "minute";
        })
        (byLb {
          title = "Load balancer capacity units";
          description = "ConsumedLCUs: what the load balancer bills by.";
          metric = "ConsumedLCUs";
          stat = "Average";
        })
      ];
    }
    {
      title = "Network load balancers";
      collapsed = true;
      panels = [
        (byNlb {
          title = "Active flows";
          description = "ActiveFlowCount: concurrent TCP flows.";
          metric = "ActiveFlowCount";
          stat = "Average";
        })
        (byNlb {
          title = "New flows";
          description = "NewFlowCount per second.";
          metric = "NewFlowCount";
          stat = "Sum";
          per = "second";
        })
        (byNlb {
          title = "Processed bytes";
          description = "ProcessedBytes per second.";
          metric = "ProcessedBytes";
          stat = "Sum";
          per = "second";
          unit = "Bps";
        })
        (byNlb {
          title = "Target resets";
          description = "TCP_Target_Reset_Count per minute: resets sent by targets.";
          metric = "TCP_Target_Reset_Count";
          stat = "Sum";
          per = "minute";
        })
        (panel {
          title = "Healthy targets";
          description = "HealthyHostCount Minimum per target group.";
          schema = nlbTg;
          metric = "HealthyHostCount";
          stat = "Minimum";
          label = dim "TargetGroup";
          transformations = tgNames;
        })
        (panel {
          title = "Unhealthy targets";
          description = "UnHealthyHostCount Maximum per target group.";
          schema = nlbTg;
          metric = "UnHealthyHostCount";
          stat = "Maximum";
          label = dim "TargetGroup";
          transformations = tgNames;
        })
      ];
    }
  ];
}
