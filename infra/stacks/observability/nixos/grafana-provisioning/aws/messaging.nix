# The account's edge and messaging services: API Gateway (the websocket
# APIs), WAF, SES, SNS, Firehose and the NAT gateway. Only the API Gateway
# panels take the Environment selector: websocket API ids are opaque, so it
# names them. The rest are account-wide or carry the environment in names.
{ lib, aws }:
let
  inherit (aws) panel dim;
  websocketApis = {
    lns8mrx9lf = "websocket-api-gateway-prod";
    scvqawzo8b = "websocket-api-gateway-dev";
  };
  idsIn =
    env:
    lib.concatStringsSep " OR " (
      lib.attrNames (lib.filterAttrs (_: name: lib.hasSuffix "-${env}" name) websocketApis)
    );
  apiEnv = aws.idEnvVariable {
    name = "apienv";
    all = "(ApiId OR ApiName)";
    prod = "(${idsIn "prod"} OR ${aws.envTerms.prod})";
    dev = "(${idsIn "dev"} OR ${aws.envTerms.dev})";
  };
  apiNames = lib.mapAttrsToList (id: name: {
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
  }) websocketApis;
  byWebsocket =
    args:
    panel (
      {
        schema = "AWS/ApiGateway,ApiId,Stage";
        label = dim "ApiId";
        env = "$apienv";
        overrides = apiNames;
      }
      // args
    );
  byRestApi =
    args:
    panel (
      {
        schema = "AWS/ApiGateway,ApiName";
        label = dim "ApiName";
        env = "$apienv";
      }
      // args
    );
  # Rule="ALL" is the whole web ACL; regional ACLs carry a Region dimension,
  # CloudFront's don't.
  byAcl =
    args:
    aws.timeseries (
      {
        targets = [
          (aws.search {
            schema = "AWS/WAFV2,Region,Rule,WebACL";
            inherit (args) metric;
            stat = "Sum";
            per = "minute";
            terms = "Rule=\"ALL\"";
            env = false;
            label = dim "WebACL";
            refId = "A";
          })
          (aws.search {
            schema = "AWS/WAFV2,Rule,WebACL";
            inherit (args) metric;
            stat = "Sum";
            per = "minute";
            terms = "Rule=\"ALL\"";
            env = false;
            label = dim "WebACL";
            refId = "B";
          })
        ];
        unit = "cpm";
        min = 0;
      }
      // builtins.removeAttrs args [ "metric" ]
    );
  bySes =
    args:
    panel (
      {
        schema = "AWS/SES";
        env = false;
      }
      // args
    );
  byTopic =
    args:
    panel (
      {
        schema = "AWS/SNS,TopicName";
        label = dim "TopicName";
        env = false;
      }
      // args
    );
  byStream =
    args:
    panel (
      {
        schema = "AWS/Firehose,DeliveryStreamName";
        label = dim "DeliveryStreamName";
        env = false;
      }
      // args
    );
in
aws.dashboard {
  uid = "aws-messaging";
  title = "AWS edge and messaging";
  description = "API Gateway websockets, WAF, SES, SNS, Firehose and NAT from CloudWatch. Environment applies to the API Gateway panels; the rest are account-wide or name their environment, and Filter (\"prod\", \"dev\") narrows them.";
  env = apiEnv;
  rows = [
    {
      title = "API Gateway";
      panels = [
        (byWebsocket {
          title = "Websocket connects";
          description = "ConnectCount per minute.";
          metric = "ConnectCount";
          stat = "Sum";
          per = "minute";
        })
        (byWebsocket {
          title = "Websocket messages";
          description = "MessageCount per second, both directions.";
          metric = "MessageCount";
          stat = "Sum";
          per = "second";
        })
        (byWebsocket {
          title = "Websocket errors";
          description = "IntegrationError per minute: the backend integration failed.";
          metric = "IntegrationError";
          stat = "Sum";
          per = "minute";
        })
        (byWebsocket {
          title = "Websocket client errors";
          description = "ClientError per minute: 4xx, including failed authorization.";
          metric = "ClientError";
          stat = "Sum";
          per = "minute";
        })
        (byWebsocket {
          title = "Websocket integration latency";
          description = "IntegrationLatency p99.";
          metric = "IntegrationLatency";
          stat = "p99";
          unit = "ms";
        })
        (byRestApi {
          title = "REST API 5xx";
          description = "5XXError per minute per REST API.";
          metric = "5XXError";
          stat = "Sum";
          per = "minute";
        })
      ];
    }
    {
      title = "WAF";
      panels = [
        (byAcl {
          title = "Blocked requests";
          description = "BlockedRequests per minute per web ACL.";
          metric = "BlockedRequests";
        })
        (byAcl {
          title = "Allowed requests";
          description = "AllowedRequests per minute per web ACL.";
          metric = "AllowedRequests";
        })
        (byAcl {
          title = "Counted requests";
          description = "CountedRequests per minute: rules in count mode that would have matched.";
          metric = "CountedRequests";
        })
      ];
    }
    {
      title = "Email (SES) and notifications (SNS)";
      collapsed = true;
      panels = [
        (bySes {
          title = "Emails sent";
          description = "SES Send per minute, account-wide.";
          metric = "Send";
          stat = "Sum";
          per = "minute";
          label = "sent";
        })
        (bySes {
          title = "Bounce rate";
          description = "Reputation.BounceRate: SES reviews an account above 5% and may pause sending above 10%.";
          metric = "Reputation.BounceRate";
          stat = "Maximum";
          label = "bounce rate";
          unit = "percentunit";
          thresholds = aws.warnCrit 0.05 0.1;
        })
        (bySes {
          title = "Complaint rate";
          description = "Reputation.ComplaintRate: SES reviews an account above 0.1% and may pause sending above 0.5%.";
          metric = "Reputation.ComplaintRate";
          stat = "Maximum";
          label = "complaint rate";
          unit = "percentunit";
          thresholds = aws.warnCrit 0.001 0.005;
        })
        (byTopic {
          title = "SNS messages published";
          description = "NumberOfMessagesPublished per minute per topic.";
          metric = "NumberOfMessagesPublished";
          stat = "Sum";
          per = "minute";
        })
        (byTopic {
          title = "SNS deliveries failed";
          description = "NumberOfNotificationsFailed per minute per topic.";
          metric = "NumberOfNotificationsFailed";
          stat = "Sum";
          per = "minute";
        })
      ];
    }
    {
      title = "Firehose and NAT";
      collapsed = true;
      panels = [
        (byStream {
          title = "Firehose records in";
          description = "IncomingRecords per second per delivery stream.";
          metric = "IncomingRecords";
          stat = "Sum";
          per = "second";
        })
        (byStream {
          title = "Firehose records delivered";
          description = "DeliveryToHttpEndpoint.Records per minute: records the HTTP endpoint accepted. Firehose reports it only for successful attempts, so a gap while records still come in points at failed delivery: compare data freshness.";
          metric = "DeliveryToHttpEndpoint.Records";
          stat = "Sum";
          per = "minute";
        })
        (byStream {
          title = "Firehose data freshness";
          description = "DeliveryToHttpEndpoint.DataFreshness Maximum: age of the oldest record not yet delivered.";
          metric = "DeliveryToHttpEndpoint.DataFreshness";
          stat = "Maximum";
          unit = "s";
        })
        (panel {
          title = "NAT bytes out";
          description = "BytesOutToDestination per second per NAT gateway: traffic NAT bills by the gigabyte.";
          schema = "AWS/NATGateway,NatGatewayId";
          metric = "BytesOutToDestination";
          stat = "Sum";
          per = "second";
          label = dim "NatGatewayId";
          env = false;
          unit = "Bps";
        })
        (panel {
          title = "NAT port allocation errors";
          description = "ErrorPortAllocation per minute: connections refused for lack of source ports.";
          schema = "AWS/NATGateway,NatGatewayId";
          metric = "ErrorPortAllocation";
          stat = "Sum";
          per = "minute";
          label = dim "NatGatewayId";
          env = false;
        })
      ];
    }
  ];
}
