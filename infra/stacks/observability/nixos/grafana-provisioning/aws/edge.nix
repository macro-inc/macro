# CloudFront distributions and S3 buckets. Distribution ids are opaque, so
# this dashboard's Environment selector names them; S3 bucket names and
# CloudFront function names carry the environment themselves.
{ lib, aws }:
let
  inherit (aws) panel dim;
  # Distribution ids by hostname and environment. A new distribution shows
  # its id, and only under "all", until it is added here.
  distributions = {
    E16SFEC07E2FR2 = {
      name = "api.macro.com";
      env = "prod";
    };
    E2PUX1FQMHEZWM = {
      name = "api-dev.macro.com";
      env = "dev";
    };
    E246Y4MLJMKG2E = {
      name = "static-file-service.macro.com";
      env = "prod";
    };
    E3O2KGFCOC2F4D = {
      name = "static-file-service-dev.macro.com";
      env = "dev";
    };
    E28YWJ01N8J46K = {
      name = "location.macro.com";
      env = "prod";
    };
    ESY5H9AWJVIJE = {
      name = "location-dev.macro.com";
      env = "dev";
    };
    E11ZHKP825UBP7 = {
      name = "email attachments (prod)";
      env = "prod";
    };
    E3A72Z7M62WAQK = {
      name = "*.preview.macro.com";
      env = "dev";
    };
    EM756NYE9FGYC = {
      name = "dashboard.macro.com";
      env = "prod";
    };
    E6W68YOTVMBZB = {
      name = "dashboarddev.macro.com";
      env = "dev";
    };
    E17BXLF369UBEG = {
      name = "www.macro.com";
      env = "prod";
    };
    E1YKU2ZF1GN77R = {
      name = "dev.macro.com";
      env = "dev";
    };
    E38ZCQD668KBCC = {
      name = "link.macro.com";
      env = "prod";
    };
    ESKFZMUI7ODD7 = {
      name = "www.macro.new";
      env = "prod";
    };
    E5APDDXIPMRE8 = {
      name = "bookmarkpdf.com";
      env = "prod";
    };
    EXDOEMGP3EWQ5 = {
      name = "email attachments (dev)";
      env = "dev";
    };
    EPK8CLYSVSD07 = {
      name = "www.linksharing-demo-dev.macro.com";
      env = "dev";
    };
    E1PQW26Q8BS6RC = {
      name = "apollo-testing.macro.com";
      env = "dev";
    };
  };
  idsIn =
    env:
    lib.concatStringsSep " OR " (lib.attrNames (lib.filterAttrs (_: d: d.env == env) distributions));
  edgeEnv = aws.idEnvVariable {
    name = "edgeenv";
    all = "(DistributionId OR BucketName OR FunctionName)";
    prod = "(${idsIn "prod"} OR ${aws.envTerms.prod})";
    dev = "(${idsIn "dev"} OR ${aws.envTerms.dev})";
  };
  distributionNames = lib.mapAttrsToList (id: d: {
    matcher = {
      id = "byName";
      options = id;
    };
    properties = [
      {
        id = "displayName";
        value = d.name;
      }
    ];
  }) distributions;
  byDistribution =
    args:
    panel (
      {
        schema = "AWS/CloudFront,DistributionId,Region";
        label = dim "DistributionId";
        env = "$edgeenv";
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
        env = "$edgeenv";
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
  description = "CloudFront distributions (requests, errors, origin latency) and S3 bucket storage, from CloudWatch. S3 storage is daily, so its panels always show 30 days. Environment picks distributions by id (a new one appears under all until it is named in edge.nix) and buckets and functions by the prod or dev token in their names: a bucket without one, or with it run into a longer word, shows only under all.";
  env = edgeEnv;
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
          env = "$edgeenv";
        })
        (panel {
          title = "CloudFront function errors";
          description = "FunctionValidationErrors per minute per CloudFront function.";
          schema = "AWS/CloudFront,FunctionName,Region";
          metric = "FunctionValidationErrors";
          stat = "Sum";
          per = "minute";
          label = dim "FunctionName";
          env = "$edgeenv";
        })
        (panel {
          title = "CloudFront function compute";
          description = "FunctionComputeUtilization Maximum: share of the function's time limit used.";
          schema = "AWS/CloudFront,FunctionName,Region";
          metric = "FunctionComputeUtilization";
          stat = "Maximum";
          label = dim "FunctionName";
          env = "$edgeenv";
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
