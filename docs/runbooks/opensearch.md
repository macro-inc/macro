# OpenSearch alerts

Runbook for the Grafana rules on `macro-opensearch-prod` in
`infra/stacks/observability/nixos/grafana-provisioning/prod-alerts.nix`.

## Search latency

Grafana rule `opensearch-search-latency`: the domain's `SearchLatency` (average
time per shard query) has been at least 100 ms every minute for five minutes.
Normal is about 4 ms. It notifies, never pages, and resolves once five minutes
stay under 60 ms.

- Open the AWS OpenSearch dashboard in Grafana and compare Rejected searches
  and Search rate (CloudWatch `ThreadpoolSearchQueue` has the queue depth):
  rejections mean the search queue is full, so callers are sending too many
  searches at once (unified search bursts did this on November 20); no
  rejections with high latency means individual queries are slow.
- Check CPU and JVM memory pressure per node on the same dashboard: a node at
  its limit slows every shard it holds.
- Check recent deploys of the search service and the indexer for a new query
  shape or a bulk reindex.
- Levers: roll back the deploy that changed the query; throttle the caller
  sending the burst; pause a reindex. Resizing the domain is for the owners.
