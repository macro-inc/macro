# Grafana for Datadog users

Our Grafana (`https://grafana.macro-internal.com`, Google sign-in) has the
same telemetry Datadog has, from the same services: traces in Tempo, logs in
Loki, metrics in Mimir (Prometheus), and AWS metrics through CloudWatch. This
page maps what you do in Datadog to where it is in Grafana. The stack itself
is in `infra/k8s/observability/cluster`.

## Where things are

| In Datadog | In Grafana |
| --- | --- |
| APM → Service list | Dashboard **Services** (`/d/apm-services`): every service that serves requests or messages, with rate, 5xx, error spans, p50/p95/p99, and the service graph. |
| APM → a service page | Dashboard **Service** (`/d/apm-service?var-env=dev&var-service=cloud-storage-service`). Sections below. |
| APM → Service Map | The **Service graph** on either dashboard, or Explore → Tempo → Service Graph. |
| APM → Traces (search) | Explore → Tempo, TraceQL; or **Drilldown → Traces** for point-and-click breakdowns. |
| A trace's flame graph | Open the trace: the waterfall is the same, and each span has **Logs for this span** and **Related metrics**. |
| Log Explorer | Explore → Loki, or **Drilldown → Logs**. |
| Metrics Explorer | Explore → Prometheus, or **Drilldown → Metrics**. |
| Monitors | Alerting → Alert rules (defined in Nix under `infra/stacks/observability/nixos/grafana-provisioning/`). |
| Dashboards | Dashboards → folder **Macro**. Datadog's dashboards have copies there, tagged `from-datadog` (agent sessions is covered by **AI and agents**); `datadog-dashboards/MAPPING.md` (under `infra/stacks/observability/nixos/grafana-provisioning/`) maps every panel to its Datadog one. They are provisioned from Nix; change them there, not in the UI. |
| Deploy tracking | Purple deploy markers on the Service dashboards, from CI's deploy jobs. |
| LLM Observability | Dashboard **AI and agents**. |

## The service page

Pick an environment and a service at the top; **Endpoint** narrows the page to
some of what the service serves. Health, Requests and Endpoints open with the
page; every row below them is collapsed and queries only once you open it.

- **Health**: requests per second, share of HTTP requests answered 5xx, share of spans with
  status ERROR, and p50/p95/p99 over the time range.
- **Requests**: by endpoint, errors by HTTP status, latency with last week's
  p95 dashed, the full latency distribution, and where serving time goes.
  Dots on the latency graph are exemplars: click one to open a trace from that
  moment.
- **Endpoints**: one row per route (`GET /dss/items/{id}`), consumed topic, or
  span name. Click a row to narrow the page to it.
- **Calls it makes**: every downstream peer (a service's host, Kafka, a
  database, a third-party API) with its rate, errors, latency and share of the
  time spent calling out.
- **Where the time goes**: time by span kind and the service's own traced work
  (internal spans, from `traces_operations_*`) ranked by time spent.
- **Services around it**: the service graph plus callers and callees.
- **ECS tasks**: CPU and memory per task, running tasks and task starts
  (restarts and deploys show as starts). The collapsed CloudWatch row covers
  environments whose tasks don't send metrics here yet.
- **Versions**, **Traces** (latest errors and slow requests) and **Logs**.

## Differences that matter

- **Span metrics count every span; stored traces are sampled.** Rates,
  errors and latency on the dashboards come from every span, before sampling.
  Tempo keeps every prod trace with an error or a server request of 1 s or
  more, and 10% of the rest, while each service stays within its sampling
  budget (`infra/k8s/observability/cluster/modules/sampler/policies.nix`); a
  service over its budget loses traces. A trace search can miss a fast,
  healthy request, and an exemplar can point at a trace that was not kept.
- **Error spans are not 5xx.** A Rust server span ends in ERROR whenever an
  `error!` is logged inside it, even if the response was 200. Use the 5xx
  column for availability.
- **Environment names differ by sender**: Rust services say `dev` and `prod`,
  Cloudflare workers `development` and `production`.
- **Prod arrives service by service.** Until a prod service sends to Grafana,
  its page is empty for `prod`; dev has everything.

## Translating queries

Span metrics are Prometheus series with `service`, `span_kind`,
`status_code`, `endpoint`, `peer`, `http_response_status_code` and
`deployment_environment` labels, summed over the `sampler` label.

| Datadog | PromQL |
| --- | --- |
| `trace.http.request.hits{service:X}` | `sum(rate(traces_spanmetrics_calls_total{service="X",span_kind="SPAN_KIND_SERVER"}[5m]))` |
| `trace.http.request.errors{service:X}` | add `status_code="STATUS_CODE_ERROR"`, or `http_response_status_code=~"5.."` for 5xx |
| `p95:trace.http.request{service:X}` | `histogram_quantile(0.95, sum(rate(traces_spanmetrics_latency{service="X",span_kind="SPAN_KIND_SERVER"}[5m])))` |
| `... by {resource_name}` | `sum by (endpoint) (...)` |
| `... by {peer.service}` | `sum by (peer) (...)` with `span_kind=~"SPAN_KIND_(CLIENT|PRODUCER)"` |

Latency is a native histogram: there is no `_bucket` series, and
`histogram_quantile` takes the rate of `traces_spanmetrics_latency` directly.

Internal spans count in `traces_spanmetrics_*` by service only. By name they
are in `traces_operations_calls_total` and `traces_operations_latency`, with
the span's name in `endpoint`. Past 1,000 label sets for one service, new ones
count in a series labelled `otel_metric_overflow="true"`. Ids in names and
paths read `{id}`.

Metrics Datadog derived from spans and logs (`ml_obs.*`, custom log metrics)
have Grafana equivalents listed in
`infra/k8s/observability/cluster/modules/derived-metrics/MAPPING.md`, and every
ported monitor is listed in
`infra/stacks/observability/nixos/grafana-provisioning/datadog/MAPPING.md`.

For logs, Datadog's `service:X status:error` is
`{service_name="X"} | detected_level="error"` in LogQL; add `|= "text"` to search,
or `| json | field="value"` to filter on a JSON field.
