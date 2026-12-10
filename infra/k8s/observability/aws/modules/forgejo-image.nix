# Macro's Forgejo image (settings.forgejo.image): its ECR repository and the
# role GitHub Actions in the fork assumes to push to it. The nodes pull with
# their AmazonEC2ContainerRegistryPullOnly policy, so no pull secret.
{ lib, settings, ... }:
let
  inherit (lib.tf) ref;
  iam = import ./iam.nix;
  image = settings.forgejo.image;
  repoArn = ref "aws_ecr_repository.forgejo.arn";
  oidcHost = "token.actions.githubusercontent.com";
in
{
  # The account's GitHub OIDC provider, made outside this layer.
  data.aws_iam_openid_connect_provider.github.url = "https://${oidcHost}";

  resource = {
    aws_ecr_repository.forgejo = {
      name = image.repository;
      # The deploy pins a digest; a tag never moves to another image.
      image_tag_mutability = "IMMUTABLE";
      image_scanning_configuration.scan_on_push = true;
      encryption_configuration = [ { encryption_type = "AES256"; } ];
    };

    # Each build pushes one image per platform, then a multi-arch index over
    # them tagged `<tag>` (ending in `-rootless`), and tags the platform
    # images `<tag>-<platform>`. Each kind is counted on its own, newest
    # first: the platform images are kept `platformMargin` releases longer
    # than the indexes, so a kept index never loses its platform images.
    # (ECR also refuses to delete an image an index references,
    # ImageReferencedByManifestList.) Untagged images are only leftovers of a
    # build that failed before tagging.
    aws_ecr_lifecycle_policy.forgejo = {
      repository = ref "aws_ecr_repository.forgejo.name";
      policy = builtins.toJSON {
        rules =
          lib.imap1 (i: platform: {
            rulePriority = i;
            description = "Keep the newest ${
              toString (image.keepImages + image.platformMargin)
            } ${platform} images";
            selection = {
              tagStatus = "tagged";
              tagPatternList = [ "*-${platform}" ];
              countType = "imageCountMoreThan";
              countNumber = image.keepImages + image.platformMargin;
            };
            action.type = "expire";
          }) image.platforms
          ++ [
            {
              rulePriority = lib.length image.platforms + 1;
              description = "Keep the newest ${toString image.keepImages} multi-arch images for rollback";
              selection = {
                tagStatus = "tagged";
                tagPatternList = [ "*-rootless" ];
                countType = "imageCountMoreThan";
                countNumber = image.keepImages;
              };
              action.type = "expire";
            }
            {
              rulePriority = lib.length image.platforms + 2;
              description = "Expire untagged images after ${toString image.untaggedDays} days";
              selection = {
                tagStatus = "untagged";
                countType = "sinceImagePushed";
                countUnit = "days";
                countNumber = image.untaggedDays;
              };
              action.type = "expire";
            }
          ];
      };
    };

    aws_iam_role.forgejo_image_push = {
      name = image.github.role;
      description = "GitHub Actions in ${image.github.repository} pushes Forgejo images to ECR";
      max_session_duration = 3600;
      assume_role_policy = builtins.toJSON {
        Version = "2012-10-17";
        Statement = [
          {
            Effect = "Allow";
            Principal.Federated = ref "data.aws_iam_openid_connect_provider.github.arn";
            Action = "sts:AssumeRoleWithWebIdentity";
            Condition = {
              StringEquals."${oidcHost}:aud" = "sts.amazonaws.com";
              StringLike."${oidcHost}:sub" = map (r: "${image.github.subPrefix}:ref:${r}") image.github.refs;
            };
          }
        ];
      };
    };

    aws_iam_role_policy.forgejo_image_push = {
      name = "push-forgejo-image";
      role = ref "aws_iam_role.forgejo_image_push.id";
      policy = builtins.toJSON (
        iam.policy [
          {
            Effect = "Allow";
            Action = "ecr:GetAuthorizationToken";
            Resource = "*";
          }
          {
            Effect = "Allow";
            Action = [
              "ecr:BatchCheckLayerAvailability"
              "ecr:BatchGetImage"
              "ecr:GetDownloadUrlForLayer"
              "ecr:InitiateLayerUpload"
              "ecr:UploadLayerPart"
              "ecr:CompleteLayerUpload"
              "ecr:PutImage"
            ];
            Resource = repoArn;
          }
        ]
      );
    };
  };
}
