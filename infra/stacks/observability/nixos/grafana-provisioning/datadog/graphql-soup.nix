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
      name = "[PROD] GraphQL soup: cloud-storage-service target group 5xx";
      environment = "prod";
      service = "cloud-storage-service";
      inputs = [
        {
          id = "errors";
          reducer = "sum";
          query = q.cloudwatch {
            namespace = "AWS/ApplicationELB";
            metricName = "HTTPCode_Target_5XX_Count";
            dimensions = {
              LoadBalancer = [ "app/prod-gateway-alb/8e99d35bdc70b1c9" ];
              TargetGroup = [ "targetgroup/prod-cloud-storage-service-tg/efcc30d4d72a4d50" ];
            };
            statistic = "Sum";
          };
        }
      ];
      window = 900;
      comparator = ">";
      critical = 25;
      warning = 10;
      translation = "The target group's 5xx count on prod-gateway-alb, its only load balancer, summed over 15 minutes. No 5xx means no datapoints, which is OK.";
      comparison = "Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: each of Datadog's 129 warning or critical episodes overlaps a Grafana one, which starts a median minute earlier and ends a minute later, 106 of them within 5 minutes at both ends; 115 of Grafana's 118 overlap a Datadog one, and the other 3 lasted 1 to 2 minutes. Same state (OK, warning, critical) in 98.3% of minutes. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.";
    }
    {
      monitor = "graphql-soup-db-connections";
      noData = "KeepLast";
      datadogId = 23404592;
      route = "page";
      name = "[PROD] GraphQL soup: macro-db-prod connections high";
      environment = "prod";
      service = "macro-db-prod";
      inputs = [
        {
          id = "connections";
          reducer = "mean";
          query = q.cloudwatch {
            namespace = "AWS/RDS";
            metricName = "DatabaseConnections";
            dimensions.DBInstanceIdentifier = [ "macro-db-prod" ];
            statistic = "Average";
          };
        }
      ];
      window = 900;
      comparator = ">";
      critical = 1400;
      warning = 1100;
      translation = "The same CloudWatch metric Datadog reads. Datadog sees it after its AWS crawl, minutes late, and has no evaluation delay, so its last minutes are often empty; Grafana reads CloudWatch directly.";
      comparison = "Replay, 2026-11-13 05:00 to 11-28 00:00 UTC: 66 of Datadog's 70 warning episodes overlap one of Grafana's 52, which runs some of Datadog's short flaps together; they start and end a median 0 minutes apart, 48 within 5 minutes at both ends. Grafana missed four Datadog flaps of 1 to 3 minutes (11-18 17:33, 11-19 01:01, 11-24 12:17 and 12:20), and every Grafana episode overlaps a Datadog one. Same state in 99.6% of minutes, critical in neither. Live, 2026-11-27 23:43 to 11-28 00:48 UTC: neither fired.";
    }
    (
      service
      // {
        monitor = "graphql-soup-dss-cpu";
        noData = "KeepLast";
        datadogId = 23404584;
        name = "[PROD] GraphQL soup: cloud-storage-service CPU high";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "cpu";
            reducer = "mean";
            query = q.cloudwatch (dss "AWS/ECS" "CPUUtilization");
          }
        ];
        critical = 60;
        warning = 40;
        translation = "The ECS service's CPU utilization averaged over 15 minutes. `cloud-storage-service*` is cloud-storage-service-a05d5e6, the only match in the cluster; a renamed service needs its name here.";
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
        monitor = "graphql-soup-dss-tasks";
        noData = "KeepLast";
        datadogId = 23404586;
        name = "[PROD] GraphQL soup: cloud-storage-service scaled out";
        service = "cloud-storage-service";
        inputs = [
          {
            id = "tasks";
            reducer = "max";
            query = q.cloudwatch (dss "ECS/ContainerInsights" "RunningTaskCount");
          }
        ];
        comparator = ">=";
        critical = 10;
        warning = 9;
        translation = "Container Insights' running task count, its highest minute in 15 minutes, as Datadog's `max(last_15m)` of `aws.ecs.service.running`.";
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
        monitor = "graphql-soup-alb-bytes";
        datadogId = 23404578;
        name = "[PROD] GraphQL soup: prod-gateway-alb processed bytes surge";
        service = "prod-gateway-alb";
        inputs = [
          {
            id = "bytes";
            reducer = "sum";
            query = q.cloudwatch (alb "ProcessedBytes");
          }
        ];
        critical = 8000000000;
        warning = 6000000000;
        translation = "Bytes the load balancer processed in 15 minutes.";
      }
    )
    (
      service
      // {
        monitor = "graphql-soup-alb-connections";
        noData = "KeepLast";
        datadogId = 23404583;
        name = "[PROD] GraphQL soup: prod-gateway-alb active connections high";
        service = "prod-gateway-alb";
        inputs = [
          {
            id = "connections";
            reducer = "mean";
            query = q.cloudwatch (alb "ActiveConnectionCount");
          }
        ];
        critical = 15000;
        warning = 12000;
        translation = "Active connections per minute (CloudWatch's Sum), averaged over 15 minutes. Datadog sums the load balancer's per-zone series, which add up to CloudWatch's load balancer series (6284 = 2168 + 2115 + 2001 when compared).";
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
