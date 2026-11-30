# The AWS dashboards: CloudWatch views of what runs in the production account
# (us-east-1), for prod and dev, in place of Datadog's AWS integration
# dashboards. Each file takes `{ lib, aws }` (`aws` is ./lib.nix) and returns
# one dashboard; `files` is the dashboard provider's list.
{ lib }:
let
  aws = import ./lib.nix { inherit lib; };
  dashboard = file: import file { inherit lib aws; };
  names = [
    "overview"
    "ecs"
    "load-balancers"
    "lambda"
    "sqs"
    "kafka"
    "rds"
    "elasticache"
    "dynamodb"
    "opensearch"
    "edge"
    "messaging"
  ];
in
{
  files = map (name: {
    name = "aws-${name}.json";
    dashboard = dashboard (./. + "/${name}.nix");
  }) names;
}
