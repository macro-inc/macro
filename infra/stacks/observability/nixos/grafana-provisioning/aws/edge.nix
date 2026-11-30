# CloudFront distributions and S3 buckets. Neither carries an environment in
# its CloudWatch dimensions, so this dashboard has no env selector.
{ lib, aws }:
let
  inherit (aws) panel dim;
  # Distribution ids are opaque; name the ones we know by their hostname.
  # A new distribution shows its id until it is added here.
  distributions = {
    E16SFEC07E2FR2 = "api.macro.com";
    E2PUX1FQMHEZWM = "api-dev.macro.com";
    E246Y4MLJMKG2E = "static-file-service.macro.com";
    E3O2KGFCOC2F4D = "static-file-service-dev.macro.com";
    E28YWJ01N8J46K = "location.macro.com";
    ESY5H9AWJVIJE = "location-dev.macro.com";
    E11ZHKP825UBP7 = "email attachments (prod)";
    E3A72Z7M62WAQK = "*.preview.macro.com";
    EM756NYE9FGYC = "dashboard.macro.com";
    E6W68YOTVMBZB = "dashboarddev.macro.com";
    E17BXLF369UBEG = "www.macro.com";
    E1YKU2ZF1GN77R = "dev.macro.com";
    E38ZCQD668KBCC = "link.macro.com";
    ESKFZMUI7ODD7 = "www.macro.new";
  };
  distributionNames = lib.mapAttrsToList (id: name: {
    matcher = {
      id = "byName";
      options = id;
    };
    properties = [
      {
        id = "displayName";
        value = name;
      }
    ];
  }) distributions;
  byDistribution =
    args:
    panel (
      {
        schema = "AWS/CloudFront,DistributionId,Region";
        label = dim "DistributionId";
        env = false;
        overrides = distributionNames;
      }
      // args
    );
  byBucket =
    args:
    panel (
      {
        schema = "AWS/S3,BucketName,StorageType";
        label = dim "BucketName";
        env = false;
        # S3 publishes storage once a day.
        period = 86400;
        timeFrom = "30d";
        legendSort = "Last *";
        w = 12;
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-edge";
  title = "AWS CloudFront and S3";
  description = "CloudFront distributions (requests, errors, origin latency) and S3 bucket storage, from CloudWatch. S3 storage is daily, so its panels always show 30 days.";
  env = false;
  rows = [
    {
      title = "CloudFront";
      panels = [
        (byDistribution {
          title = "Requests";
          description = "Requests per second per distribution.";
          metric = "Requests";
          stat = "Sum";
          per = "second";
          unit = "reqps";
        })
        (byDistribution {
          title = "5xx error rate";
          description = "5xxErrorRate: share of requests answered 5xx (by CloudFront or the origin). A distribution with little traffic swings between 0 and 100%; the legend sorts by mean.";
          metric = "5xxErrorRate";
          stat = "Average";
          unit = "percent";
          thresholds = aws.warnCrit 1 5;
          legendSort = "Mean";
          legendCalcs = [
            "max"
            "mean"
          ];
        })
        (byDistribution {
          title = "4xx error rate";
          description = "4xxErrorRate: share of requests answered 4xx. A distribution with little traffic swings between 0 and 100%; the legend sorts by mean.";
          metric = "4xxErrorRate";
          stat = "Average";
          unit = "percent";
          legendSort = "Mean";
          legendCalcs = [
            "max"
            "mean"
          ];
        })
        (byDistribution {
          title = "Origin latency";
          description = "OriginLatency p90: time to first byte from the origin on cache misses.";
          metric = "OriginLatency";
          stat = "p90";
          unit = "ms";
        })
        (byDistribution {
          title = "Cache hit rate";
          description = "CacheHitRate.";
          metric = "CacheHitRate";
          stat = "Average";
          unit = "percent";
          legendSort = "Last *";
        })
        (byDistribution {
          title = "Bytes downloaded";
          description = "BytesDownloaded per second: what viewers fetched.";
          metric = "BytesDownloaded";
          stat = "Sum";
          per = "second";
          unit = "Bps";
        })
        (panel {
          title = "CloudFront function invocations";
          description = "FunctionInvocations per minute per CloudFront function.";
          schema = "AWS/CloudFront,FunctionName,Region";
          metric = "FunctionInvocations";
          stat = "Sum";
          per = "minute";
          label = dim "FunctionName";
          env = false;
        })
        (panel {
          title = "CloudFront function errors";
          description = "FunctionValidationErrors per minute per CloudFront function.";
          schema = "AWS/CloudFront,FunctionName,Region";
          metric = "FunctionValidationErrors";
          stat = "Sum";
          per = "minute";
          label = dim "FunctionName";
          env = false;
        })
        (panel {
          title = "CloudFront function compute";
          description = "FunctionComputeUtilization Maximum: share of the function's time limit used.";
          schema = "AWS/CloudFront,FunctionName,Region";
          metric = "FunctionComputeUtilization";
          stat = "Maximum";
          label = dim "FunctionName";
          env = false;
          unit = "percent";
        })
      ];
    }
    {
      title = "S3 storage (daily)";
      panels = [
        (byBucket {
          title = "Bucket size, Standard";
          description = "BucketSizeBytes for Standard storage, daily.";
          metric = "BucketSizeBytes";
          stat = "Average";
          terms = "StorageType=\"StandardStorage\"";
          unit = "bytes";
        })
        (byBucket {
          title = "Objects";
          description = "NumberOfObjects, daily.";
          metric = "NumberOfObjects";
          stat = "Average";
          terms = "StorageType=\"AllStorageTypes\"";
        })
      ];
    }
  ];
}
