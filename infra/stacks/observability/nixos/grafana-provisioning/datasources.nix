# Grafana's datasources provisioning document. The uids are what dashboards,
# rules and links name, so they stay fixed wherever Grafana runs.
#
# `urls` holds the query endpoints Grafana reaches: `prometheus`, `loki`, `tempo`.
{ urls }:
{
  apiVersion = 1;
  datasources = [
    {
      name = "CloudWatch";
      uid = "cloudwatch";
      type = "cloudwatch";
      access = "proxy";
      editable = false;
      jsonData = {
        authType = "default";
        defaultRegion = "us-east-1";
      };
    }
    {
      name = "Prometheus";
      uid = "prometheus";
      type = "prometheus";
      access = "proxy";
      url = urls.prometheus;
      editable = false;
      isDefault = true;
      jsonData = {
        timeInterval = "30s";
        exemplarTraceIdDestinations = [
          {
            # The sampler's span metrics name the exemplar label `trace_id`.
            name = "trace_id";
            datasourceUid = "tempo";
          }
        ];
      };
    }
    {
      # The same Mimir, asking it not to shard (`Sharding-Control: 1`), for
      # queries that read a few known series, such as the SLO load balancer
      # counts (slo/dashboards.nix). Mimir splits every sum into 16 shard
      # queries: for one series that is 16 times the work, and a dashboard of
      # them queues for seconds behind its own shards. Leave aggregations over
      # many series on `prometheus`, which shards them in parallel.
      name = "Prometheus, one shard";
      uid = "prometheus-one-shard";
      type = "prometheus";
      access = "proxy";
      url = urls.prometheus;
      editable = false;
      jsonData = {
        timeInterval = "30s";
        httpHeaderName1 = "Sharding-Control";
      };
      # Not a secret: Grafana keeps every custom header value here.
      secureJsonData.httpHeaderValue1 = "1";
    }
    {
      name = "Loki";
      uid = "loki";
      type = "loki";
      access = "proxy";
      url = urls.loki;
      editable = false;
      jsonData.derivedFields = [
        {
          name = "trace_id";
          matcherType = "label";
          matcherRegex = "trace_id";
          datasourceUid = "tempo";
          url = "$\${__value.raw}";
          urlDisplayLabel = "View trace";
        }
      ];
    }
    {
      name = "Tempo";
      uid = "tempo";
      type = "tempo";
      access = "proxy";
      url = urls.tempo;
      editable = false;
      jsonData = {
        # Attribute names and values (autocomplete, variables) come from the last
        # 3 hours of the range. Tempo answers them by reading every block in the
        # window: 7 days was ~2,000 jobs and 25 GB, 1-2 minutes, past Grafana's
        # 30s timeout. Grafana's default (30 minutes) asks the ingesters only,
        # which miss attributes no recent trace had.
        timeRangeForTags = 10800;
        serviceMap.datasourceUid = "prometheus";
        nodeGraph.enabled = true;
        tracesToLogsV2 = {
          datasourceUid = "loki";
          spanStartTimeShift = "-1m";
          spanEndTimeShift = "1m";
          tags = [
            {
              key = "service.name";
              value = "service_name";
            }
            {
              key = "deployment.environment";
              value = "deployment_environment";
            }
          ];
          # FireLens logs do not always have a trace ID; show the service's logs in the span window.
          filterByTraceID = false;
          filterBySpanID = false;
        };
        tracesToMetrics = {
          datasourceUid = "prometheus";
          tags = [
            {
              key = "service.name";
              value = "service";
            }
          ];
          queries = [
            {
              name = "Recorded span rate";
              query = "sum(rate(traces_spanmetrics_calls_total{$\${__tags}}[5m]))";
            }
          ];
        };
      };
    }
  ];
}
