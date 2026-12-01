import type { Client } from '@urql/core';

let client: Client;
export function setClient(value: Client) {
  client = value;
}
export function getGraphqlSoupClient() {
  return client;
}
// The page's rows are already entity-shaped; mapping is a transport boundary.
export function graphqlSoupEntity(item: { id: string; name: string }) {
  return {
    ...item,
    type: 'channel',
    ownerId: 'viewer',
    channelType: 'private',
  };
}
