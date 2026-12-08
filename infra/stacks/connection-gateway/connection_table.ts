import type * as aws from '@pulumi/aws';
import { DynamoDBTable } from '../../packages/resources';

export const getConnectionGatewayTable = (): {
  table: aws.dynamodb.Table;
  policy: aws.iam.Policy;
} => {
  const connectionGatewayTableComponent = new DynamoDBTable(
    'connection-gateway',
    {
      baseName: 'connection-gateway-table',
      attributes: [
        { name: 'PK', type: 'S' },
        { name: 'SK', type: 'S' },
      ] as aws.types.input.dynamodb.TableAttribute[],
      hashKey: 'PK',
      rangeKey: 'SK',
      globalSecondaryIndexes: [
        {
          name: 'ConnectionPkIndex',
          hashKey: 'SK',
          rangeKey: 'PK',
          projectionType: 'ALL',
        },
      ] as aws.types.input.dynamodb.TableGlobalSecondaryIndex[],
      // The gateway stamps every row and refreshes it while the socket is
      // open, so rows an instance left behind are deleted.
      ttl: { attributeName: 'expires_at' },
    }
  );

  return {
    table: connectionGatewayTableComponent.table,
    policy: connectionGatewayTableComponent.policy,
  };
};
