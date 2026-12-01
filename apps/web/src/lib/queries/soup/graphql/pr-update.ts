import { queryClient } from '@queries/client';
import { pullRequestMentionKeys } from '@queries/storage/keys';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { createSignal } from 'solid-js';

const [version, setVersion] = createSignal(0);

/** Reproject loaded rows after a gateway update, including rows in grouped pages. */
export function notifyPullRequestSoupUpdated(): void {
  setVersion((value) => value + 1);
}

/** A page read that started before the push cannot replace its newer metadata. */
export function applyCachedPullRequestUpdate(
  record: Extract<GraphqlSoupItem, { __typename: 'GraphqlSoupForeignEntity' }>
): Extract<GraphqlSoupItem, { __typename: 'GraphqlSoupForeignEntity' }> {
  if (record.foreignEntitySource !== 'github_pull_request') {
    return record;
  }
  version();
  const cached = queryClient.getQueryData<ForeignEntity | null>(
    pullRequestMentionKeys.foreignEntity(record.id).queryKey
  );
  if (
    cached?.foreignEntitySource === 'github_pull_request' &&
    Date.parse(cached.updatedAt) >= Date.parse(record.updatedAt)
  ) {
    // Both feeds carry saved metadata. Replace it so a sparse snapshot after
    // reopening cannot resurrect closing fields from the previous page.
    return {
      ...record,
      sourceMetadata: cached.metadata,
      updatedAt: cached.updatedAt,
    };
  }
  return record;
}
