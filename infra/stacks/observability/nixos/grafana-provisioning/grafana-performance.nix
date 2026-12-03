# Grafana's own speed: which pages, API calls, datasources and dashboards are
# slow, with history. Metrics are Grafana's /metrics, which the cluster's node
# Alloy scrapes from both pods (job `observability/grafana`); the dashboard
# breakdown is Grafana's request log in Loki, whose `referer` is the page
# that asked (`router_logging`, infra/k8s/observability/cluster/modules/grafana.nix).
{ lib }:
let
  l = import ./apm/lib.nix { inherit lib; };
  inherit (l)
    loki
    quantile
    target
    series
    stacked
    table
    split
    at
    ;

  job = ''job="observability/grafana"'';
  sel = parts: "{${lib.concatStringsSep "," ([ job ] ++ parts)}}";
  rateOf =
    window: metric: parts:
    "rate(${metric}${sel parts}[${window}])";
  sumBy =
    by: window: metric: parts:
    "sum by (${by}) (${rateOf window metric parts})";
  # The quantile `q` of a classic histogram, by `by`.
  pct =
    q: by: window: metric: parts:
    quantile q (sumBy "${by}, le" window "${metric}_bucket" parts);

  # Requests a page makes. Health checks, the scrape and the live websocket
  # (open for as long as a tab is) are left out.
  http = "grafana_http_request_duration_seconds";
  pages = [ ''handler!~"/api/health|/metrics|/api/live/ws"'' ];
  # Panel queries and resource calls (tag lookups) from people, by datasource
  # type or plugin; alert rules don't go through this layer.
  panelQueries = "grafana_caching_query_caching_request_duration_seconds";
  resourceCalls = "grafana_caching_resource_caching_request_duration_seconds";
  # Every call into a datasource plugin, alert rules included.
  plugin = "grafana_plugin_request_duration_seconds";
  # HTTP requests to the datasources' servers (not CloudWatch, which uses the AWS SDK).
  outgoing = "grafana_datasource_request_duration_seconds";

  # Grafana's request log, one line per API call a browser page made, with
  # `time_ms` and `dashboard`: the dashboard's UID (its page or a single
  # panel of it), `home` for the home page, or the page's first path segment
  # (`/explore`, `/alerting`). The node Alloy keeps only the referer's path.
  requests =
    handlers:
    ''{namespace="observability", app="grafana"} |= "msg=\"Request Completed\"" |= "handler=${handlers}" |~ "referer=\"?https?://" | regexp `time_ms=(?P<time_ms>\d+) .*referer="?https?://[^/]+/(?:d(?:-solo)?/(?P<dashboard>[^/?" ]+)|(?P<page>[a-z-]*))` | label_format dashboard=`{{ if .dashboard }}{{ .dashboard }}{{ else if .page }}/{{ .page }}{{ else }}home{{ end }}`'';
  dsQueries = requests "/api/ds/query";
  apiCalls = requests "/api/";
  millis = q: "${q} | unwrap time_ms | __error__=\"\"";
  lokiTarget =
    refId: legendFormat: expr:
    target refId legendFormat expr // { datasource = loki; };
  lokiInstant =
    refId: legendFormat: expr:
    lokiTarget refId legendFormat expr // { queryType = "instant"; };
  # Per-dashboard series are sparse (a dashboard is open now and then), so
  # each sample is drawn as a point.
  onLoki =
    panel:
    lib.recursiveUpdate panel {
      datasource = loki;
      fieldConfig.defaults.custom.showPoints = "always";
    };

  # Bars, one per dashboard, from one instant query over the range.
  bars = title: description: unit: expr: {
    type = "bargauge";
    datasource = loki;
    inherit title description;
    targets = [ (lokiInstant "A" "{{dashboard}}" expr) ];
    fieldConfig.defaults = {
      inherit unit;
      min = 0;
      color.mode = "continuous-BlYlRd";
    };
    options = {
      orientation = "horizontal";
      displayMode = "basic";
      showUnfilled = true;
      valueMode = "text";
      namePlacement = "top";
      # Grafana turns a Loki instant result into one table: a bar per row.
      reduceOptions = {
        values = true;
        fields = "Value #A";
        limit = 20;
        calcs = [ ];
      };
    };
  };
  byDashboard = q: "sort_desc(topk(20, ${q}))";

  rows = [
    {
      title = "Dashboards";
      lines = [
        (split 9 [
          (bars "Panel query p95 by dashboard"
            "95th percentile of the time Grafana took to answer a dashboard's panel queries (/api/ds/query), over the range. A dashboard is its UID; home is the home page; /explore and others are pages."
            "ms"
            (byDashboard "quantile_over_time(0.95, ${millis dsQueries} [$__range]) by (dashboard)")
          )
          (bars "Panel query time by dashboard"
            "Seconds Grafana spent answering each dashboard's panel queries over the range: how heavy a dashboard is, times how often it is open."
            "s"
            (byDashboard "sum by (dashboard) (sum_over_time(${millis dsQueries} [$__range])) / 1000")
          )
          (bars "Panel queries by dashboard"
            "Panel query requests (/api/ds/query) each dashboard made over the range. One request can carry several of a panel's queries."
            "short"
            (byDashboard "sum by (dashboard) (count_over_time(${dsQueries} [$__range]))")
          )
        ])
        (split 8 [
          (onLoki (
            series "Panel query p95 by dashboard"
              "95th percentile per step of the time Grafana took to answer each dashboard's panel queries."
              "ms"
              [
                (lokiTarget "A" "{{dashboard}}"
                  "quantile_over_time(0.95, ${millis dsQueries} [$__auto]) by (dashboard)"
                )
              ]
          ))
          (onLoki (
            series "Slowest API call by page"
              "The slowest API call (any /api/ handler: queries, dashboard JSON, search, tag lookups) a page made, per step."
              "ms"
              [
                (lokiTarget "A" "{{dashboard}}" "max_over_time(${millis apiCalls} [$__auto]) by (dashboard)")
              ]
          ))
        ])
        [
          (at 0 24 10 {
            type = "logs";
            datasource = loki;
            title = "Requests over two seconds";
            description = "Every request Grafana took more than two seconds to answer, with the page that made it (referer).";
            targets = [
              (lokiTarget "A" ""
                ''{namespace="observability", app="grafana"} |= "msg=\"Request Completed\"" | logfmt | time_ms > 2000 | line_format "{{.time_ms}} ms  {{.status}}  {{.method}} {{.handler}}  {{.referer}}"''
              )
            ];
            options = {
              showTime = true;
              wrapLogMessage = true;
              sortOrder = "Descending";
              enableLogDetails = true;
            };
          })
        ]
      ];
    }
    {
      title = "Requests";
      lines = [
        (split 8 [
          (series "p95 by handler"
            "95th percentile of Grafana's response time per API route and page, per step. Health checks, the metrics scrape and the live websocket are left out."
            "s"
            [ (target "A" "{{handler}}" (pct "0.95" "handler" "$__rate_interval" http pages)) ]
          )
          (stacked "Requests by handler" "" "reqps" [
            (target "A" "{{handler}}" (sumBy "handler" "$__rate_interval" "${http}_count" pages))
          ])
        ])
        [
          (at 0 24 10 (table {
            title = "Handlers over the range";
            description = "Every API route and page Grafana served over the range, both pods together.";
            key = [ "handler" ];
            sortBy = "p95";
            columns = [
              {
                refId = "A";
                title = "Requests/s";
                unit = "reqps";
                expr = sumBy "handler" "$__range" "${http}_count" pages;
              }
              {
                refId = "B";
                title = "p50";
                unit = "s";
                expr = pct "0.5" "handler" "$__range" http pages;
              }
              {
                refId = "C";
                title = "p95";
                unit = "s";
                expr = pct "0.95" "handler" "$__range" http pages;
              }
              {
                refId = "D";
                title = "p99";
                unit = "s";
                expr = pct "0.99" "handler" "$__range" http pages;
              }
              {
                refId = "E";
                title = "5xx";
                unit = "percentunit";
                expr = "(${
                  sumBy "handler" "$__range" "${http}_count" (pages ++ [ ''status_code=~"5.."'' ])
                } or 0 * ${sumBy "handler" "$__range" "${http}_count" pages}) / ${
                  sumBy "handler" "$__range" "${http}_count" pages
                }";
              }
            ];
          }))
        ]
      ];
    }
    {
      title = "Datasources";
      lines = [
        (split 8 [
          (series "Panel query p95 by datasource"
            "95th percentile of people's panel queries per datasource type, per step. Alert rules are not in it."
            "s"
            [
              (target "A" "{{datasource_type}}" (
                pct "0.95" "datasource_type" "$__rate_interval" panelQueries [ ''query_type="dashboard"'' ]
              ))
            ]
          )
          (series "Resource call p95 by plugin"
            "95th percentile of people's resource calls per datasource plugin, per step: variable values, tag and label lookups (Tempo's are /api/datasources/uid/:uid/resources/*)."
            "s"
            [ (target "A" "{{plugin_id}}" (pct "0.95" "plugin_id" "$__rate_interval" resourceCalls [ ])) ]
          )
          (series "Datasource server p95"
            "95th percentile of the HTTP requests Grafana sends each datasource's server, per step, alert rules included. CloudWatch is not in it (AWS SDK)."
            "s"
            [ (target "A" "{{datasource}}" (pct "0.95" "datasource" "$__rate_interval" outgoing [ ])) ]
          )
        ])
        [
          (at 0 24 10 (table {
            title = "Datasource plugin calls over the range";
            description = "Every call into a datasource plugin over the range, by plugin and kind (queryData: queries; callResource: lookups), people's and alert rules' together.";
            key = [
              "plugin_id"
              "endpoint"
            ];
            sortBy = "p95";
            columns = [
              {
                refId = "A";
                title = "Calls/s";
                unit = "reqps";
                expr = sumBy "plugin_id, endpoint" "$__range" "${plugin}_count" [ ];
              }
              {
                refId = "B";
                title = "p50";
                unit = "s";
                expr = pct "0.5" "plugin_id, endpoint" "$__range" plugin [ ];
              }
              {
                refId = "C";
                title = "p95";
                unit = "s";
                expr = pct "0.95" "plugin_id, endpoint" "$__range" plugin [ ];
              }
              {
                refId = "D";
                title = "p99";
                unit = "s";
                expr = pct "0.99" "plugin_id, endpoint" "$__range" plugin [ ];
              }
              {
                refId = "E";
                title = "Errors";
                unit = "percentunit";
                expr = "(${sumBy "plugin_id, endpoint" "$__range" "${plugin}_count" [ ''status!="ok"'' ]} or 0 * ${
                  sumBy "plugin_id, endpoint" "$__range" "${plugin}_count" [ ]
                }) / ${sumBy "plugin_id, endpoint" "$__range" "${plugin}_count" [ ]}";
              }
            ];
          }))
        ]
      ];
    }
    {
      title = "Grafana pods";
      collapsed = true;
      lines = [
        (split 8 [
          (series "CPU" "Cores each Grafana pod uses." "short" [
            (target "A" "{{pod}}"
              ''sum by (pod) (rate(container_cpu_usage_seconds_total{namespace="observability", pod=~"grafana-.*", container="grafana"}[$__rate_interval]))''
            )
          ])
          (series "Memory" "Working set of each Grafana pod; the limit is 1 GiB." "bytes" [
            (target "A" "{{pod}}"
              ''sum by (pod) (container_memory_working_set_bytes{namespace="observability", pod=~"grafana-.*", container="grafana"})''
            )
          ])
          (series "Alert rule evaluation p95"
            "95th percentile of alert rule evaluations, per step: they share the pods and datasources with people."
            "s"
            [
              (target "A" "{{pod}}" (
                pct "0.95" "pod" "$__rate_interval" "grafana_alerting_rule_evaluation_duration_seconds" [ ]
              ))
            ]
          )
        ])
      ];
    }
  ];
in
{
  uid = "grafana-performance";
  title = "Grafana performance";
  schemaVersion = 39;
  version = 1;
  editable = false;
  tags = [
    "macro"
    "observability"
  ];
  timezone = "browser";
  refresh = "1m";
  time = {
    from = "now-24h";
    to = "now";
  };
  description = "Why Grafana is slow: page and API latency by handler, panel query latency by dashboard and datasource, and Grafana's own pods.";
  panels = l.layout rows;
}
