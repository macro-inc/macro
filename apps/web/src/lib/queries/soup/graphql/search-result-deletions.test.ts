import {
  emailFolderWrite,
  holdEmailRestore,
} from '@queries/email/trash-visibility';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import { createEmailRestoreDeletionExchange } from '@service-storage/email-restore-deletions';
import {
  SoupUpdatesDocument,
  type SoupUpdatesSubscription,
} from '@service-storage/graphql/generated/graphql';
import type { InfiniteData } from '@tanstack/solid-query';
import { QueryClient } from '@tanstack/solid-query';
import {
  createClient,
  type Exchange,
  makeResult,
  type OperationResult,
} from '@urql/core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  filter,
  makeSubject,
  map,
  merge,
  mergeMap,
  pipe,
  share,
  subscribe,
} from 'wonka';
import { soupKeys } from '../keys';
import { dropDeletedSearchResults } from './search-result-deletions';

let testQueryClient: QueryClient;
vi.mock('../../client', () => ({
  get queryClient() {
    return testQueryClient;
  },
}));

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];
type SearchData = InfiniteData<{ results: UnifiedSearchResponseItem[] }>;

const searchKey = [...soupKeys.search._def, 'invoice'];

function emailResult(threadId: string): UnifiedSearchResponseItem {
  return {
    type: 'email',
    id: threadId,
    thread_id: threadId,
    link_id: 'link',
    owner_id: 'macro|owner@example.com',
    user_id: 'macro|owner@example.com',
    participants: [],
    email_message_search_results: [],
    created_at: '2026-12-01T00:00:00Z',
    updated_at: '2026-12-01T00:00:00Z',
    inbox_visible: true,
    is_draft: false,
    is_important: false,
    is_read: true,
  };
}

const deletion = (threadId: string): SoupPatch => ({
  __typename: 'GraphqlCacheDeletion',
  graphqlTypeName: 'GraphqlSoupEmailThread',
  entityId: threadId,
});

const searchedThreads = () =>
  testQueryClient
    .getQueryData<SearchData>(searchKey)
    ?.pages.flatMap((page) => page.results.map((result) => result.id));

/** The patches the restore exchange hands on for a deletion of `threadId`
 * that reaches the socket while `restore` holds the thread, once the restore
 * is answered and the primary no longer has the thread. */
async function deletionConfirmedAfterRestore(
  threadId: string,
  restore: ReturnType<typeof holdEmailRestore>
): Promise<SoupPatch[]> {
  const frames = makeSubject<{ data: { soupUpdates: SoupPatch[] } }>();
  const transport: Exchange = () => (operations$) => {
    const operations = pipe(operations$, share);
    return merge([
      pipe(
        operations,
        filter((operation) => operation.kind === 'query'),
        map((operation) =>
          makeResult(operation, {
            data: { user: { id: 'user', soupEntity: null } },
          })
        )
      ),
      pipe(
        operations,
        filter((operation) => operation.kind === 'subscription'),
        mergeMap((operation) =>
          pipe(
            frames.source,
            map((payload) => makeResult(operation, payload))
          )
        )
      ),
    ]);
  };
  const client = createClient({
    url: 'http://localhost/graphql',
    exchanges: [createEmailRestoreDeletionExchange(), transport],
  });
  const delivered: OperationResult<SoupUpdatesSubscription>[] = [];
  const { unsubscribe } = pipe(
    client.subscription(SoupUpdatesDocument, {}),
    subscribe((result) => delivered.push(result))
  );
  try {
    frames.next({ data: { soupUpdates: [deletion(threadId)] } });
    restore.settle([threadId]);
    await vi.waitFor(() => expect(delivered).toHaveLength(2));
    return delivered.flatMap((result) => result.data?.soupUpdates ?? []);
  } finally {
    unsubscribe();
  }
}

describe('dropDeletedSearchResults', () => {
  let restore: ReturnType<typeof holdEmailRestore> | undefined;
  beforeEach(() => {
    testQueryClient = new QueryClient();
    testQueryClient.setQueryData<SearchData>(searchKey, {
      pages: [{ results: [emailResult('one'), emailResult('two')] }],
      pageParams: [null],
    });
  });
  afterEach(() => {
    restore?.release();
    restore = undefined;
  });

  // A busy cache hands the Trash's deletion on to the searches only after
  // the Undo that came meanwhile put the thread back in them.
  it("keeps a thread an Undo brought back when its Trash's deletion lands after the Undo", () => {
    restore = holdEmailRestore(emailFolderWrite(), ['one']);
    dropDeletedSearchResults([deletion('one'), deletion('two')]);
    expect(searchedThreads()).toEqual(['one']);
  });

  it('drops the thread once no restore holds it', () => {
    restore = holdEmailRestore(emailFolderWrite(), ['one']);
    restore.release();
    dropDeletedSearchResults([deletion('one')]);
    expect(searchedThreads()).toEqual(['two']);
  });

  it('drops a thread the restore holds when its deletion was checked against the primary after the restore', async () => {
    restore = holdEmailRestore(emailFolderWrite(), ['one']);
    const patches = await deletionConfirmedAfterRestore('one', restore);
    expect(patches).toEqual([deletion('one')]);
    dropDeletedSearchResults(patches);
    expect(searchedThreads()).toEqual(['two']);
  });
});
