#!/bin/sh
# LocalStack ready hook: the vault's KMS key under alias/connector-local.
set -eu
key=$(awslocal kms create-key --query KeyMetadata.KeyId --output text)
awslocal kms create-alias --alias-name alias/connector-local --target-key-id "$key"
