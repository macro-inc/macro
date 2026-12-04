import { createRequest, type Exchange, makeOperation } from '@urql/core';
import { map, pipe } from 'wonka';
import { DriveFoldersDocument } from './graphql/generated/graphql';

export const DRIVE_FOLDERS_READ_REVISION = 'driveFoldersReadRevision';
let revision = 0;
const catalogKey = createRequest(DriveFoldersDocument, {}).key;

export function nextDriveFoldersRevision(): number {
  return ++revision;
}

/** Stamp the catalog at transport dispatch, after the cache exchanges. */
export const driveFoldersNetworkExchange: Exchange =
  ({ forward }) =>
  (operations) =>
    forward(
      pipe(
        operations,
        map((operation) =>
          operation.kind === 'query' && operation.key === catalogKey
            ? makeOperation('query', operation, {
                ...operation.context,
                [DRIVE_FOLDERS_READ_REVISION]: nextDriveFoldersRevision(),
              })
            : operation
        )
      )
    );
