# infra/stacks/monitoring/monitors/graphql-soup.ts
{ q, ... }:
let
  # Datadog's `servicename:cloud-storage-service*` in cloud-storage-cluster-prod.
  dss = namespace: metricName: {
    inherit namespace metricName;
    dimensions = {
      ClusterName = [ "cloud-storage-cluster-prod" ];
      ServiceName = [ "cloud-storage-service-a05d5e6" ];
    };
    statistic = "Average";
  };
  alb = metricName: {
    namespace = "AWS/ApplicationELB";
    inherit metricName;
    dimensions.LoadBalancer = [ "app/prod-gateway-alb/8e99d35bdc70b1c9" ];
    statistic = "Sum";
  };
  # Datadog reads these without an evaluation delay; CloudWatch has the last
  # minute or two late, so the window's last minutes are often empty in both.
  service = {
    route = "notify";
    environment = "prod";
    window = 900;
    comparator = ">";
  };
  # Datadog's `resource_name:post_/dss/items/soup/graphql` (and the websocket's
  # `get_…/ws`) is the span metrics' `endpoint`, the served request's method
  # and route, counted by the cluster's trace sampler from every span.
  graphql = "POST /dss/items/soup/graphql";
  served =
    endpoint:
    ''deployment_environment="prod", service="cloud-storage-service", span_kind="SPAN_KIND_SERVER", endpoint="${endpoint}"'';
  requests =
    endpoint: status:
    q.prometheus "sum(increase(traces_spanmetrics_calls_total{${served endpoint}${status}}[15m]))";
  latency =
    quantile:
    q.prometheus "histogram_quantile(${quantile}, sum(increase(traces_spanmetrics_latency{${served graphql}}[30m])))";
  spans = "The span metrics break a service's spans down by `endpoint` (https://github.com/macro-inc/macro/pull/12451). Prod spans don't reach the cluster yet (the services' Rust entrypoint sends their traces to Grafana in dev only), so no data until they do.";
  # The four per-operation monitors read Datadog's resource for the
  # `graphql.execute` span, its `resource.name` attribute.
  perOperation =
    {
      monitor,
      datadogId,
      name,
    }:
    {
      inherit monitor datadogId name;
      route = "notify";
      status = "not-ported";
      reason = "Datadog groups the `graphql.execute` span by its resource, the `resource.name` cloud-storage-service sets on it (`graphql.<type>.<operationName>`, unauthenticated callers as `graphql.<type>.unauthenticated`). The span metrics count an internal span by its span name (the `endpoint` of `traces_operations_*`), so every operation is one series, `graphql.execute`. Porting needs the trace sampler's `operation` (`infra/k8s/observability/cluster/modules/sampler/dimensions.nix`) to take a span's `resource.name` when it has one.";
    };
in
{
  source = "monitors/graphql-soup.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "graphql-soup-dss-5xx";
      duplicateDelivery = true;
      datadogId = 23404593;
      route = "page";
      name = "[PROD] GraphQL soup: cloud-storage-service target group 5xx rate";
      environment = "prod";
      service = "cloud-storage-service";
      inputs = map (
        { id, metricName }:
        {
          inherit id;
          reducer = "sum";
          query = q.cloudwatch {
            namespace = "AWS/ApplicationELB";
            inherit metricName;
            dimensions = {
              LoadBalancer = [ "app/prod-gateway-alb/8e99d35bdc70b1c9" ];
              TargetGroup = [ "targetgroup/prod-cloud-storage-service-tg/efcc30d4d72a4d50" ];
            };
            statistic = "Sum";
          };
        }
      ) [
        {
          id = "errors";
          metricName = "HTTPCode_Target_5XX_Count";
        }
        {
          id = "requests";
          metricName = "RequestCount";
        }
      ];
      value = "$errors / ($requests + 1000)";
      window = 900;
      comparator = ">";
      critical = 0.005;
      resolve.critical = 0.004;
      translation = "The target group's 5xx responses as a share of its requests on prod-gateway-alb, its only load balancer, over 15 minutes, with 1,000 added to the requests as Datadog's query does, so a quiet window needs more errors to cross 0.5%. No 5xx means no datapoints, which sums to 0.";
      comparison = "Not compared since the monitor became a rate on 2026-12-05. As a count (> 25, warning > 10), replay 2026-11-13 05:00 to 11-28 00:00 UTC: 115 of Grafana's 118 episodes overlapped Datadog's 129, same state in 98.3% of minutes.";
    }
    (
      service
      // {
        monitor = "gateway-alb-rejected-connections";
        datadogId = null;
        name = "[PROD] prod-gateway-alb rejecting connections";
        service = "prod-gateway-alb";
        inputs = [
          {
            id = "rejected";
            reducer = "sum";
            query = q.cloudwatch (alb "RejectedConnectionCount");
          }
        ];
        critical = 4;
        translation = "Connections the load balancer rejected in 15 minutes. It reports the metric only when it rejects some, so no data is OK.";
      }
    )
    (
      service
      // {
        monitor = "dss-cpu-at-capacity";
        noData = "KeepLast";
        datadogId = null;
        name = "[PROD] cloud-storage-service CPU high at its task cap";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "cpu";
            reducer = "mean";
            query = q.cloudwatch (dss "AWS/ECS" "CPUUtilization");
          }
          {
            id = "desired";
            reducer = "min";
            query = q.cloudwatch (dss "ECS/ContainerInsights" "DesiredTaskCount");
          }
        ];
        # The service's autoscaling cap (`maxCapacity` in
        # infra/stacks/cloud-storage-service/cloud-storage-service.ts).
        value = "$cpu * ($desired >= 7)";
        critical = 70;
        translation = "The ECS service's CPU utilization averaged over 15 minutes, counted only while Container Insights' desired task count stayed at the autoscaling cap of 7 the whole window. Datadog multiplies each minute's CPU by whether that minute's desired count is at the cap, so a window that reaches the cap partway counts here only once it holds.";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-dss-memory";
        noData = "KeepLast";
        datadogId = 23404579;
        name = "[PROD] GraphQL soup: cloud-storage-service memory high";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "memory";
            reducer = "mean";
            query = q.cloudwatch (dss "AWS/ECS" "MemoryUtilization");
          }
        ];
        critical = 70;
        warning = 50;
        translation = "The ECS service's memory utilization averaged over 15 minutes, for cloud-storage-service-a05d5e6.";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-db-cpu";
        noData = "KeepLast";
        datadogId = 23404585;
        name = "[PROD] GraphQL soup: macro-db-prod CPU high";
        service = "macro-db-prod";
        inputs = [
          {
            id = "cpu";
            reducer = "mean";
            query = q.cloudwatch {
              namespace = "AWS/RDS";
              metricName = "CPUUtilization";
              dimensions.DBInstanceIdentifier = [ "macro-db-prod" ];
              statistic = "Average";
            };
          }
        ];
        critical = 70;
        warning = 50;
        translation = "macro-db-prod's CPU utilization averaged over 15 minutes.";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-resolver-error-logs";
        duplicateDelivery = true;
        datadogId = 23404573;
        name = "[PROD] GraphQL soup: {{[@graphql.resource].name}} resolver error logs high";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "errors";
            query = q.loki ''sum by (graphql_resource) (count_over_time({service_name="cloud-storage-service", deployment_environment="prod"} |~ "${
              q.words [ "graphql resolver error" ]
            }" | detected_level="error" [15m]))'';
          }
        ];
        critical = 50;
        warning = 20;
        translation = "Datadog's log query in Loki, per `graphql_resource` (Datadog's `@graphql.resource`). Validated on dev's logs, where the same query finds resolver errors by operation. Prod logs reach Loki when cloud-storage-service's prod sending is turned on; until then this rule has no data.";
        comparison = "None yet: prod's cloud-storage-service logs aren't in Loki. Datadog triggered 57 times and warned 172 times in its last 15 days (2026-11-15 to 11-30).";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-web-cache-logs";
        datadogId = 23404589;
        name = "[PROD] GraphQL soup: web-app graphql-cache error logs";
        service = "web-app";
        inputs = [
          {
            id = "errors";
            # Datadog's unquoted `graphql-cache` matches "graphql cache ipc
            # timeout" lines; read here as the two words in sequence.
            query = q.loki ''sum(count_over_time({service_name="web-app"} |~ "${q.words [ "graphql-cache" ]}" | detected_level="error" [15m]))'';
          }
        ];
        critical = 150;
        warning = 75;
        translation = "Datadog's log query in Loki: the browser's logs in every environment, as Datadog's query has no `env`. Browsers send their logs to Loki only from development builds so far; prod browsers send to Datadog (330 matching lines in its last week). The rule reads `graphql-cache` as the two words in sequence with any separators between them but a lone dot (`graphql.cache` is one word to Datadog's tokenizer); whether Datadog also matches the words apart its last 15 days can't tell: no error line had them apart.";
        comparison = "None yet: prod browsers' logs aren't in Loki. Datadog has no event for it in its last 15 days.";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-latency-p50";
        datadogId = 23404569;
        name = "[PROD] GraphQL soup: median request latency high";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "seconds";
            query = latency "0.5";
          }
        ];
        window = 1800;
        critical = 1;
        warning = 0.5;
        translation = "The median duration of POST /dss/items/soup/graphql over 30 minutes, from the span metrics' latency histogram, which is exponential (within a few percent; Datadog's percentiles are within 1%). ${spans}";
        comparison = "None yet: no series per endpoint. Datadog has no event for it in its last 15 days (2026-11-15 to 11-30).";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-latency-p95";
        datadogId = 23404581;
        name = "[PROD] GraphQL soup: p95 request latency high";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "seconds";
            query = latency "0.95";
          }
        ];
        window = 1800;
        critical = 10;
        warning = 8;
        translation = "The same at p95. ${spans}";
        comparison = "None yet: no series per endpoint. Datadog has no event for it in its last 15 days (2026-11-15 to 11-30).";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-error-spans";
        datadogId = 23404572;
        name = "[PROD] GraphQL soup: request error spans high";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "errors";
            query = requests graphql '', status_code="STATUS_CODE_ERROR"'';
          }
        ];
        critical = 40;
        warning = 20;
        translation = "Failed POST /dss/items/soup/graphql server spans in 15 minutes (Datadog's `trace.http.server.request.errors`). ${spans}";
        comparison = "Not per endpoint yet. Over all of cloud-storage-service's served requests on dev, the day to 2026-11-30 07:00 UTC, the span metrics count 32450 failed and Datadog 32278. Datadog has no event for it in its last 15 days (2026-11-15 to 11-30).";
      }
    )
    (perOperation {
      monitor = "graphql-soup-operation-errors";
      datadogId = 23404574;
      name = "[PROD] GraphQL soup: {{resource_name.name}} resolver errors high";
    })
    (perOperation {
      monitor = "graphql-soup-operation-error-rate";
      datadogId = 23404582;
      name = "[PROD] GraphQL soup: {{resource_name.name}} error rate high";
    })
    (perOperation {
      monitor = "graphql-soup-operation-latency-p95";
      datadogId = 23404587;
      name = "[PROD] GraphQL soup: {{resource_name.name}} p95 latency high";
    })
    (perOperation {
      monitor = "graphql-soup-unauthenticated-mutations";
      datadogId = 23404588;
      name = "[PROD] GraphQL soup: unauthenticated mutations";
    })
    (
      service
      // {
        monitor = "graphql-soup-request-volume";
        datadogId = 23404577;
        name = "[PROD] GraphQL soup: request volume surge";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "requests";
            query = requests graphql "";
          }
        ];
        critical = 100000;
        warning = 75000;
        resolve = {
          critical = 80000;
          warning = 60000;
        };
        translation = "POST /dss/items/soup/graphql requests in 15 minutes (Datadog's `trace.http.server.request.hits`), resolving only once back past Datadog's recovery thresholds. While the critical rule holds between its threshold and its recovery threshold, the warning rule fires too, where Datadog shows critical alone. ${spans}";
        comparison = "None yet: no series per endpoint. Datadog triggered 3 times and warned 4 times in its last 15 days (2026-11-15 to 11-30).";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-websocket-surge";
        datadogId = 23404580;
        name = "[PROD] GraphQL soup: websocket upgrade surge";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "upgrades";
            query = requests "GET /dss/items/soup/graphql/ws" "";
          }
        ];
        critical = 1800;
        warning = 1200;
        resolve = {
          critical = 1400;
          warning = 950;
        };
        translation = "Websocket upgrades (GET /dss/items/soup/graphql/ws) in 15 minutes, resolving only once back past Datadog's recovery thresholds. While the critical rule holds between its threshold and its recovery threshold, the warning rule fires too, where Datadog shows critical alone. ${spans}";
        comparison = "None yet: no series per endpoint. Datadog triggered 123 times and warned 376 times in its last 15 days (2026-11-15 to 11-30).";
      }
    )
  ];
}
