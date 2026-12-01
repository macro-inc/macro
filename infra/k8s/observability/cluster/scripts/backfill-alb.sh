# Copy the SLO load balancer counts (`albMetrics` in the host stack's
# grafana-provisioning/slo/default.nix) from CloudWatch into Mimir for a past
# period: the history the cloudwatch-metrics Alloy can't write, which only
# reads the newest bucket. Run it after a service is added, a target group
# moves or a latency bound changes, or to fill a gap (the Alloy writes nothing
# for about 15 minutes after it restarts).
#
#   nix run .#backfill-alb -- [--hours N] [--service NAME] [--url PUSH_URL]
#
# --hours: how far back from the newest finished bucket (default 696, 29
#   days; Mimir accepts samples up to its 30-day out-of-order window old).
# --service: one service (as in slo/objectives.nix) instead of all.
# --url: a Prometheus remote-write URL; by default a port-forward to the
#   cluster's Mimir (kubectl context `observability`).
#
# Needs AWS credentials that can call cloudwatch:GetMetricData in us-east-1.
# It writes exactly what the Alloy writes (same names, labels, timestamps), so
# a bucket already there is left as it is; Mimir counts a bucket whose value
# changed since as a duplicate and keeps the first.
hours=696
only=""
url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --hours) hours="$2"; shift 2 ;;
    --service) only="$2"; shift 2 ;;
    --url) url="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

spec="$ALB_SERIES"
bucket=$(jq -r .bucket "$spec")
work=$(mktemp -d)
trap 'rm -rf "$work"; [ -n "${forward:-}" ] && kill "$forward" 2>/dev/null' EXIT

if [ -z "$url" ]; then
  port=18080
  kubectl --context observability -n observability port-forward svc/mimir "$port:8080" >"$work/forward.log" 2>&1 &
  forward=$!
  until grep -q "Forwarding from" "$work/forward.log"; do
    kill -0 "$forward" 2>/dev/null || { cat "$work/forward.log" >&2; exit 1; }
    sleep 1
  done
  url="http://127.0.0.1:$port/api/v1/push"
fi

# The newest bucket the Alloy has read: the one that ended `bucket` seconds
# before the current bucket began.
now=$(date +%s)
end=$(( now / bucket * bucket - bucket ))
start=$(( end - hours * 3600 ))
iso() { date -u -d "@$1" +%Y-%m-%dT%H:%M:%SZ; }
echo "backfilling $(iso "$start") to $(iso "$end") into $url"

jq -c '.services[]' "$spec" | while read -r service; do
  name=$(jq -r .service <<<"$service")
  if [ -n "$only" ] && [ "$name" != "$only" ]; then continue; fi

  # One GetMetricData query per series, by its key (requests, errors, ...).
  jq -c --slurpfile spec "$spec" --argjson bucket "$bucket" '
    . as $s
    | [$spec[0].series | to_entries[] | {
        Id: .key,
        MetricStat: {
          Metric: {
            Namespace: "AWS/ApplicationELB",
            MetricName: .value.metricName,
            Dimensions: [
              {Name: "LoadBalancer", Value: $s.loadBalancer},
              {Name: "TargetGroup", Value: $s.targetGroup}
            ]
          },
          Period: $bucket,
          Stat: (if .key == "within" then $s.withinStatistic else .value.statistic end)
        }
      }]' <<<"$service" >"$work/queries.json"

  aws cloudwatch get-metric-data --region us-east-1 \
    --start-time "$(iso "$start")" --end-time "$(iso "$end")" \
    --metric-data-queries "file://$work/queries.json" \
    --output json >"$work/data.json"

  # Prometheus text format, one family after another, each sample with its
  # bucket's start in milliseconds.
  jq -r --slurpfile spec "$spec" --argjson s "$service" '
    ($spec[0].series) as $series
    | ("service=\"\($s.service)\",target_group=\"\($s.targetGroup)\",load_balancer=\"\($s.loadBalancer)\"") as $labels
    | .MetricDataResults
    | group_by(.Id)[]
    | map(. as $r | [$r.Timestamps, $r.Values] | transpose[] | {id: $r.Id, t: .[0], v: .[1]})
    | .[]
    | "\($series[.id].name){\($labels)\(if .id == "within" then ",le=\"\($s.le)\"" else "" end)} \(.v) \(.t | sub("\\+00:00$"; "Z") | fromdateiso8601 * 1000)"
  ' "$work/data.json" >"$work/samples.prom"

  echo "$name: $(wc -l <"$work/samples.prom") samples"
  promtool push metrics --label "job=$(jq -r .job "$spec")" "$url" "$work/samples.prom" >/dev/null
done
