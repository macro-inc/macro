import { revalidateActivityQueries } from '@queries/activity/push-registry';
import { createClient, type Exchange } from '@urql/core';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { fromPromise, fromValue, mergeMap, pipe } from 'wonka';
import { createProjectReferencesQuery } from './project-references';

const PROJECT = 'project-a';
const DATABASE = 'database-1';
const PIPELINE = 'pipeline-1';

/** A server listing one database row and one pipeline row, counting reads;
 * `hold` keeps a read's answer until it says so. */
function serverClient(hold?: (answer: () => void) => void) {
  let reads = 0;
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      mergeMap((operation) => {
        if (operation.kind === 'query') reads += 1;
        const answer = () => ({
          operation,
          data: {
            user: {
              __typename: 'GraphqlUser',
              id: 'viewer',
              visibleInitiative: {
                __typename: 'GraphqlSoupInitiative',
                id: PROJECT,
                referencingDatabaseRows: [
                  {
                    __typename: 'GraphqlDatabaseRowReference',
                    id: 'row-1',
                    databaseId: DATABASE,
                    tableId: 'table-1',
                    databaseName: `Roadmap ${reads}`,
                    title: null,
                  },
                ],
                referencingPipelineRows: [
                  {
                    __typename: 'GraphqlCrmPipelineRowReference',
                    id: 'row-2',
                    pipelineId: PIPELINE,
                    pipelineName: 'Deals',
                    recordType: null,
                    recordId: null,
                    title: null,
                  },
                ],
              },
            },
          },
          stale: false,
          hasNext: false,
        });
        if (!hold) return fromValue(answer());
        const value = answer();
        return fromPromise(
          new Promise<typeof value>((resolve) => hold(() => resolve(value)))
        );
      })
    );
  const client = createClient({
    url: 'http://test.invalid/graphql',
    exchanges: [exchange],
  });
  return { client, reads: () => reads };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
});

const settle = () => new Promise((resolve) => setTimeout(resolve, 20));

it('reads again for activity about the project or a database or pipeline it lists, and nothing else', async () => {
  const { client, reads } = serverClient();
  const panel = createRoot((cleanup) => {
    dispose = cleanup;
    return createProjectReferencesQuery(
      () => client,
      () => PROJECT
    );
  });
  await vi.waitFor(() => expect(panel.references()).toHaveLength(2));
  expect(reads()).toBe(1);

  await revalidateActivityQueries(client, new Set(['channel', 'other']));
  await settle();
  expect(reads()).toBe(1);

  // A listed database renamed elsewhere: the panel shows its new name.
  await revalidateActivityQueries(client, new Set([DATABASE]));
  await vi.waitFor(() => expect(reads()).toBe(2));
  await vi.waitFor(() =>
    expect(
      panel.references().map((reference) => reference.containerName)
    ).toContain('Roadmap 2')
  );

  await revalidateActivityQueries(client, new Set([PIPELINE]));
  await vi.waitFor(() => expect(reads()).toBe(3));
});

it('reads again for any activity that lands during its first read, whose listed rows it does not know yet', async () => {
  const held: Array<() => void> = [];
  const { client, reads } = serverClient((answer) => held.push(answer));
  const panel = createRoot((cleanup) => {
    dispose = cleanup;
    return createProjectReferencesQuery(
      () => client,
      () => PROJECT
    );
  });
  await vi.waitFor(() => expect(held).toHaveLength(1));

  // A listed database renamed while the first read is out.
  const told = revalidateActivityQueries(client, new Set([DATABASE]));
  held.shift()?.();
  await vi.waitFor(() => expect(reads()).toBe(2));
  held.shift()?.();
  await told;
  await vi.waitFor(() => expect(panel.references()).toHaveLength(2));

  // Once it knows them, unrelated activity reads nothing.
  await revalidateActivityQueries(client, new Set(['other']));
  await settle();
  expect(reads()).toBe(2);
});
