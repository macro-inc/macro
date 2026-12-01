# Copy the SLO load balancer counts (`albMetrics` in the host stack's
# grafana-provisioning/slo/default.nix) from CloudWatch into Mimir for a past
# period: the history the cloudwatch-metrics Alloy can't write, which only
# reads the newest bucket. Run it after a service is added, a target group
# moves or a latency bound changes, or to fill a gap (the Alloy writes nothing
# for about 15 minutes after it restarts).
#
#   nix run .#backfill-alb -- [--hours N] [--service NAME] [--url PUSH_URL]
#
# --hours: how far back from half an hour ago (default 696, 29 days; Mimir
#   accepts samples up to its 30-day out-of-order window old).
# --service: one service (as in slo/objectives.nix) instead of all.
# --url: a Mimir remote-write URL ending in /api/v1/push; its query API is
#   read under /prometheus next to it. By default a port-forward to the
#   cluster's Mimir (kubectl context `observability`).
#
# Needs AWS credentials that can call cloudwatch:GetMetricData in us-east-1.
# It writes what the Alloy writes (same names, labels, timestamps), and only
# the buckets Mimir doesn't have: Mimir would take a second, different value
# for an old bucket and refuse one for a series' newest. Samples older than
# 13 hours may be invisible to queries until Mimir uploads them (up to about
# three hours), so run one backfill at a time, and not twice for the same
# period within that time.
hours=696
only=""
url=""
while [ $# -gt 0 ]; do
  case "$1" in
    --hours) hours="$2"; shift 2 ;;
    --service)
      only="$2"
      [ -n "$only" ] || { echo "--service needs a name" >&2; exit 2; }
      shift 2 ;;
    --url) url="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

# Mimir takes samples up to 30 days older than its newest; keep a margin.
case "$hours" in
  ""|*[!0-9]*|????*) hours=0 ;;
  *) hours=$((10#$hours)) ;;
esac
if [ "$hours" -lt 1 ] || [ "$hours" -gt 696 ]; then
  echo "--hours is a whole number from 1 to 696 (29 days)" >&2
  exit 2
fi

spec="$ALB_SERIES"
bucket=$(jq -r .bucket "$spec")
job=$(jq -r .job "$spec")
if [ -n "$only" ] && ! jq -e --arg s "$only" 'any(.services[]; .service == $s)' "$spec" >/dev/null; then
  echo "unknown service: $only (one of: $(jq -r '[.services[].service] | join(", ")' "$spec"))" >&2
  exit 2
fi
work=$(mktemp -d)
trap 'rm -rf "$work"; [ -n "${forward:-}" ] && kill "$forward" 2>/dev/null' EXIT

# Prometheus remote write 1.0's request, the fields Mimir reads.
cat >"$work/remote.proto" <<'PROTO'
syntax = "proto3";
message WriteRequest { repeated TimeSeries timeseries = 1; }
message TimeSeries { repeated Label labels = 1; repeated Sample samples = 2; }
message Label { string name = 1; string value = 2; }
message Sample { double value = 1; int64 timestamp = 2; }
PROTO

if [ -z "$url" ]; then
  # A free local port on 127.0.0.1 only, so nothing else listening there can
  # take the writes.
  kubectl --context observability -n observability port-forward --address 127.0.0.1 svc/mimir :8080 >"$work/forward.log" 2>&1 &
  forward=$!
  until port=$(grep -oE '^Forwarding from 127\.0\.0\.1:[0-9]+' "$work/forward.log" | grep -oE '[0-9]+$'); do
    kill -0 "$forward" 2>/dev/null || { cat "$work/forward.log" >&2; exit 1; }
    sleep 1
  done
  url="http://127.0.0.1:$port/api/v1/push"
fi
case "$url" in
  */api/v1/push) query="${url%/api/v1/push}/prometheus/api/v1/query" ;;
  *) echo "--url must end in /api/v1/push" >&2; exit 2 ;;
esac

# Up to half an hour ago, well behind the buckets the Alloy is writing (it
# reads each one five to ten minutes after it ends), so the two never race.
now=$(date +%s)
end=$(( now / bucket * bucket - 1800 ))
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
  # Every page of every query must be complete: a missing 5xx page would
  # read as an available service.
  if ! jq -e '[.MetricDataResults[].StatusCode] | all(. == "Complete")' "$work/data.json" >/dev/null; then
    echo "$name: CloudWatch returned incomplete data:" >&2
    jq -c '.MetricDataResults[] | select(.StatusCode != "Complete") | {Id, StatusCode, Messages}' "$work/data.json" >&2
    exit 1
  fi

  # The buckets Mimir already has, as "<name>/<le>/<timestamp ms>": each
  # latency bound is its own series.
  selector="service=\"$name\",target_group=\"$(jq -r .targetGroup <<<"$service")\",load_balancer=\"$(jq -r .loadBalancer <<<"$service")\",job=\"$job\""
  curl -sfG "$query" \
    --data-urlencode "query={__name__=~\"alb_target_.+\",$selector}[$((end - start))s]" \
    --data-urlencode "time=$((end - 1))" |
    jq '[.data.result[] | .metric as $m | .values[] | "\($m.__name__)/\($m.le // "")/\(.[0] * 1000 | round)"] | map({(.): true}) | add // {}' >"$work/existing.json"

  # The missing samples, each series' labels (sorted, as remote write wants)
  # with its samples in time order, at its bucket's start in milliseconds, as
  # a protobuf text WriteRequest.
  jq -r --slurpfile spec "$spec" --slurpfile existing "$work/existing.json" --argjson s "$service" --arg job "$job" '
    ($spec[0].series) as $series
    | [.MetricDataResults[] | . as $r | [$r.Timestamps, $r.Values] | transpose[]
        | {
            labels: ({
              __name__: $series[$r.Id].name,
              job: $job,
              service: $s.service,
              target_group: $s.targetGroup,
              load_balancer: $s.loadBalancer
            } + (if $r.Id == "within" then {le: $s.le} else {} end)),
            t: (.[0] | sub("\\+00:00$"; "Z") | fromdateiso8601 * 1000),
            v: .[1]
          }
        | select($existing[0]["\(.labels.__name__)/\(.labels.le // "")/\(.t)"] | not)]
    | "# samples: \(length)",
      (group_by(.labels)[]
        | "timeseries {",
          (.[0].labels | to_entries | sort_by(.key)[] | "  labels { name: \"\(.key)\" value: \"\(.value)\" }"),
          (sort_by(.t)[] | "  samples { value: \(.v) timestamp: \(.t) }"),
          "}")
  ' "$work/data.json" >"$work/request.txtpb"

  samples=$(head -1 "$work/request.txtpb" | grep -oE '[0-9]+$')
  echo "$name: $samples samples, $(jq length "$work/existing.json") already there"
  if [ "$samples" -gt 0 ]; then
    # Remote write as the Alloy sends it: a snappy-compressed protobuf.
    # (promtool push appends its own path to the URL, which Mimir lacks.)
    protoc --proto_path="$work" --encode=WriteRequest remote.proto \
      <"$work/request.txtpb" >"$work/request.pb"
    snzip -c -t raw "$work/request.pb" >"$work/request.sz"
    # Only a 2xx is a write: a redirect is not followed, so it fails too.
    status=$(curl -sS -o "$work/response" -w '%{http_code}' -X POST "$url" \
      -H "Content-Type: application/x-protobuf" \
      -H "Content-Encoding: snappy" \
      -H "X-Prometheus-Remote-Write-Version: 0.1.0" \
      --data-binary "@$work/request.sz")
    case "$status" in
      2??) ;;
      *)
        echo "$name: Mimir answered HTTP $status:" >&2
        cat "$work/response" >&2
        exit 1
        ;;
    esac
  fi
done
