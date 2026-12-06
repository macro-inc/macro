# infra/stacks/monitoring/monitors/opensearch.ts
{ q, ... }:
{
  source = "monitors/opensearch.ts";
  interval = "1m";
  monitors = [
    {
      monitor = "opensearch-storage-low";
      datadogId = 21836655;
      route = "notify";
      name = "[AWS] Opensearch Storage Decreasing";
      environment = "prod";
      service = "opensearch";
      inputs = [
        {
          id = "free";
          reducer = "mean";
          query = q.cloudwatchMath {
            # The domain's series (not each node's): its smallest node's free
            # space, in MB.
            expression = "SEARCH('{AWS/ES,ClientId,DomainName} MetricName=\"FreeStorageSpace\" (DomainName=\"macro-opensearch-prod\" OR DomainName=\"macro-opensearch-dev\")', 'Minimum', 60)";
            label = "\${PROP('Dim.DomainName')}";
          };
        }
      ];
      window = 3600;
      delay = 900;
      comparator = "<";
      noData = "KeepLast";
      critical = 10000;
      warning = 20000;
      translation = "Datadog's `by {environment}` as the two domains in us-east-1, dev and prod, each a series labelled with its domain. Free space is in MB.";
    }
  ];
}
