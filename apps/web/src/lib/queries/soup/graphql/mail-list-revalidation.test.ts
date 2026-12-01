import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { registerActiveGraphqlSoupQuery } from './active-queries';
import {
  revalidateMailAttachmentListsForSoupUpdates,
  revalidateMailFolderLists,
} from './mail-list-revalidation';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

function thread(attachments: unknown[]): SoupPatch {
  return {
    __typename: 'SoupUpdated',
    item: {
      __typename: 'GraphqlSoupEmailThread',
      id: crypto.randomUUID(),
      attachments,
    },
  } as unknown as SoupPatch;
}

/** A mounted list whose email filter reads `tree`. */
function registerList(
  tree: unknown,
  options: { cacheMaintained?: () => boolean } = {}
) {
  const refresh = vi.fn(async () => {});
  onTestFinished(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh,
      input: () => ({ initial: { filters: { emailFilter: { tree } } } }),
      ...options,
    })
  );
  return refresh;
}

const important = { literal: { importance: true } };
const attachment = (kind: string) => ({ literal: { attachment: kind } });
const PDFS = { and: { left: important, right: attachment('pdf') } };

describe('revalidateMailAttachmentListsForSoupUpdates', () => {
  it('refreshes lists filtered by attachment kind when a thread with attachments arrives', async () => {
    const pdfs = registerList(PDFS);
    const either = registerList({
      or: { left: attachment('pdf'), right: attachment('document') },
    });
    const unfiltered = registerList(important);
    const negated = registerList({ not: attachment('image') });

    await revalidateMailAttachmentListsForSoupUpdates(
      [thread([{ mimeType: 'application/pdf' }])],
      true
    );

    expect(pdfs).toHaveBeenCalledTimes(1);
    expect(either).toHaveBeenCalledTimes(1);
    expect(negated).toHaveBeenCalledTimes(1);
    expect(unfiltered).not.toHaveBeenCalled();
  });

  it('ignores threads without attachments and other patches', async () => {
    const pdfs = registerList(PDFS);

    await revalidateMailAttachmentListsForSoupUpdates(
      [
        thread([]),
        {
          __typename: 'GraphqlCacheDeletion',
          graphqlTypeName: 'GraphqlSoupEmailThread',
          entityId: crypto.randomUUID(),
        },
      ],
      false
    );

    expect(pdfs).not.toHaveBeenCalled();
  });

  it('leaves a list the cache keeps current alone', async () => {
    const maintained = registerList(PDFS, { cacheMaintained: () => true });

    await revalidateMailAttachmentListsForSoupUpdates(
      [thread([{ mimeType: 'application/pdf' }])],
      true
    );

    expect(maintained).not.toHaveBeenCalled();
  });

  it('refreshes a maintained list when the cache did not take the push', async () => {
    const maintained = registerList(PDFS, { cacheMaintained: () => true });

    await revalidateMailAttachmentListsForSoupUpdates(
      [thread([{ mimeType: 'application/pdf' }])],
      false
    );

    expect(maintained).toHaveBeenCalledTimes(1);
  });
});

describe('revalidateMailFolderLists', () => {
  function registerView(emailView: string) {
    const refresh = vi.fn(async () => {});
    onTestFinished(
      registerActiveGraphqlSoupQuery({
        isEnabled: () => true,
        refresh,
        input: () => ({ initial: { emailView } }),
      })
    );
    return refresh;
  }

  it('reads Spam and Trash again and leaves other mail lists alone', async () => {
    const spam = registerView('SPAM');
    const trash = registerView('TRASH');
    const all = registerView('ALL');

    await revalidateMailFolderLists();

    expect(spam).toHaveBeenCalledTimes(1);
    expect(trash).toHaveBeenCalledTimes(1);
    expect(all).not.toHaveBeenCalled();
  });
});
