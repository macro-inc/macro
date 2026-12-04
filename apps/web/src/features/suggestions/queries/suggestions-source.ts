import { routineSuggestionKeys } from '@app/features/routine-suggestions/queries/keys';
import { useUserId } from '@core/context/user';
import { deepEqual } from '@core/util/compareUtils';
import { getDefaultTimezone } from '@core/util/cron';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import {
  type DraftLifecycleChange,
  subscribeToDraftLifecycleChanges,
} from '@queries/email/draft-lifecycle-events';
import { queryReadyGate } from '@queries/gate';
import { scheduledActionClient } from '@service-scheduled-action/client';
import {
  notifyManager,
  queryOptions,
  useQuery,
  useQueryClient,
} from '@tanstack/solid-query';
import { ResultAsync } from 'neverthrow';
import { createEffect, createMemo, onCleanup } from 'solid-js';
import type { SuggestionsSource } from '../context/suggestions-source';
import {
  draftOrigin,
  type Suggestion,
  type SuggestionFeed,
  withoutDraft,
} from '../core/suggestion';
import { useSuggestionsFlag } from '../use-suggestions-flag';
import { toFeed, toSuggestion } from './decode';
import { generationOptions } from './generation';
import { suggestionsKeys } from './keys';

/** How often to read the feed again while a run or a generation is under way. */
const WORKING_POLL_MS = 10_000;

export function feedOptions(
  userId: string,
  enabled: boolean,
  generating: boolean
) {
  return queryOptions({
    ...suggestionsKeys.feed(userId),
    queryFn: async () =>
      toFeed(
        await throwOnErr(() =>
          scheduledActionClient.listSuggestions({
            timezone: getDefaultTimezone(),
          })
        )
      ),
    enabled,
    // Nothing is polled unless something is being worked on: a card's run,
    // or a generation that may add or change cards.
    refetchInterval: (query) =>
      generating ||
      query.state.data?.suggestions.some(
        (suggestion) => suggestion.status === 'running'
      )
        ? WORKING_POLL_MS
        : false,
  });
}

/** A feed read a write started. */
interface WriteRead {
  done: Promise<unknown>;
}

/** `feed` with `suggestion` open, added at its end if the feed no longer lists it. */
function reopened(
  feed: SuggestionFeed,
  suggestion: Suggestion
): SuggestionFeed {
  const open = (held: Suggestion): Suggestion => ({ ...held, status: 'open' });
  const listed = feed.suggestions.some((other) => other.id === suggestion.id);

  return {
    ...feed,
    suggestions: listed
      ? feed.suggestions.map((other) =>
          other.id === suggestion.id ? open(other) : other
        )
      : [...feed.suggestions, open(suggestion)],
  };
}

/**
 * The person's suggestions from the scheduler service. Nothing is read while suggestions
 * are off. The feed is read each time For you opens, again after each write,
 * since the server decides where a suggestion goes next, every ten seconds
 * while a run or a generation is under way, and when Mail deletes, sends or
 * restores a draft a card links.
 */
export function useSuggestionsSource(): SuggestionsSource {
  const enabled = useSuggestionsFlag();
  const userId = useUserId();
  const generation = useQuery(() =>
    generationOptions(userId() ?? '', enabled() && userId() !== undefined)
  );
  // Guarded: an unguarded read of a pending query suspends the page.
  const generating = () =>
    queryReadyGate(generation) && generation.data.state === 'running';
  const feed = useQuery(() => ({
    ...feedOptions(
      userId() ?? '',
      enabled() && userId() !== undefined,
      generating()
    ),
    // As the Routines list does: what changed elsewhere while For you was
    // closed, such as a draft deleted in Mail, shows when it opens again.
    refetchOnMount: 'always' as const,
  }));
  const queryClient = useQueryClient();
  const key = () => feedOptions(userId() ?? '', false, false).queryKey;
  // The feed read the latest write started. Polls aren't counted: a write
  // waits only on reads that replaced its own.
  let latestRead: WriteRead | undefined;
  const refresh = async () => {
    const read: WriteRead = { done: feed.refetch() };
    latestRead = read;
    await followReplacingReads(read);
  };
  // A later write's read replaces this one's, and a write after that can
  // replace it again: wait until the read followed settles with no newer
  // write read started while it was out, so a write isn't let go on a feed
  // from before it. A read started after it settled replaced nothing.
  const followReplacingReads = async (own: WriteRead) => {
    let followed = own;
    // Bounded: reads that keep replacing each other must not hold the row.
    for (let turn = 0; turn < 4; turn++) {
      await followed.done;
      const last = latestRead;
      if (!last || last === followed) return;
      followed = last;
    }
  };
  // Each write to a suggestion, counted, so a write's late follow-up can
  // tell whether a newer one has been made to it since.
  const writes: Record<string, number> = {};
  const wrote = (id: string) => {
    writes[id] = (writes[id] ?? 0) + 1;
    return writes[id];
  };
  /** The feed held for `asked`, with `suggestion` back in it, open. */
  const putBack = (asked: ReturnType<typeof key>, suggestion: Suggestion) =>
    queryClient.setQueryData(asked, (held: SuggestionFeed | undefined) =>
      held ? reopened(held, suggestion) : held
    );
  // The read after a restore may fail: the restore stands, unless the
  // suggestion was written to again since.
  const refreshKeeping = async (
    asked: ReturnType<typeof key>,
    suggestion: Suggestion,
    write: number
  ) => {
    await refresh();
    const failed = queryClient.getQueryState(asked)?.status === 'error';
    if (failed && writes[suggestion.id] === write) putBack(asked, suggestion);
  };
  // The sidebar's Ideas count is the routine suggestions feature's read, and
  // a dismissed routine suggestion takes its idea with it. A read already
  // out may predate the dismissal, so it is dropped, not joined.
  const refreshIdeas = async () => {
    const ideas = { queryKey: routineSuggestionKeys.all.queryKey };
    await queryClient.cancelQueries(ideas);
    await queryClient.invalidateQueries(ideas);
  };
  /** Replace one suggestion in the feed held for `asked`, without a read. */
  const patch = (
    asked: ReturnType<typeof key>,
    id: string,
    change: (suggestion: Suggestion) => Suggestion
  ) =>
    queryClient.setQueryData(asked, (held: SuggestionFeed | undefined) =>
      held
        ? {
            ...held,
            suggestions: held.suggestions.map((other) =>
              other.id === id ? change(other) : other
            ),
          }
        : held
    );

  // A draft deleted or sent in Mail, in this tab or another. The cards that
  // link it drop it at once, and the feed is read once the server has the
  // change: not for a delete still queued behind an earlier write, which the
  // read would find. The server closes a reply's suggestion a moment after
  // the reply is delivered, so a card still open after that read is read
  // once more, a poll later.
  let answerCheck: ReturnType<typeof setTimeout> | undefined;
  let unmounted = false;
  const isOpen = (id: string) =>
    queryClient
      .getQueryData(key())
      ?.suggestions.some((held) => held.id === id && held.status === 'open');
  const followAnswer = async (suggestionId: string) => {
    await refresh();
    if (unmounted || !isOpen(suggestionId)) return;
    clearTimeout(answerCheck);
    answerCheck = setTimeout(
      () => fireAndForget(refresh(), 'suggestions'),
      WORKING_POLL_MS
    );
  };
  const draftChanged = (change: DraftLifecycleChange) => {
    const held = queryClient.getQueryData(key());
    if (!held) return;
    if (change.restoration) {
      const { originalDraftId } = change.restoration;
      if (
        draftOrigin(held, originalDraftId) ||
        draftOrigin(held, change.draftId)
      )
        fireAndForget(refresh(), 'suggestions');
      return;
    }
    if (!change.deleted && !change.sent) return;
    const origin = draftOrigin(held, change.draftId);
    if (!origin) return;
    queryClient.setQueryData(key(), (now: SuggestionFeed | undefined) =>
      now ? withoutDraft(now, change.draftId) : now
    );
    if (change.sent)
      fireAndForget(followAnswer(origin.suggestion.id), 'suggestions');
    else if (!change.queued) fireAndForget(refresh(), 'suggestions');
  };
  onCleanup(subscribeToDraftLifecycleChanges(draftChanged));
  onCleanup(() => {
    unmounted = true;
    clearTimeout(answerCheck);
  });

  // A generation that just ended may have written its last cards after the
  // feed was last read.
  createEffect((wasGenerating: boolean) => {
    const now = generating();
    if (wasGenerating && !now) fireAndForget(refresh(), 'suggestions');

    return now;
  }, false);

  // FE-49: the feed is read again under open cards; a suggestion that didn't
  // change keeps its object, so its card isn't rebuilt.
  const shown = createMemo<SuggestionFeed | undefined>((previous) => {
    if (!queryReadyGate(feed)) return undefined;
    const next = feed.data;

    return {
      counts: next.counts,
      topics: next.topics,
      suggestions: next.suggestions.map((suggestion) => {
        const before = previous?.suggestions.find(
          (other) => other.id === suggestion.id
        );
        return before && deepEqual(before, suggestion) ? before : suggestion;
      }),
    };
  });

  return {
    feed: shown,
    failed: () => feed.isError && shown() === undefined,
    retry: () => fireAndForget(refresh(), 'suggestions'),
    refresh,
    async accept(suggestion) {
      // The answer belongs to the feed it was asked from.
      const asked = key();
      wrote(suggestion.id);
      const { changed } = await throwOnErr(() =>
        scheduledActionClient.acceptSuggestion({
          suggestionId: suggestion.id,
          body: { updatedAt: suggestion.updatedAt },
        })
      );
      // The refusal carries the suggestion as it is now: show that, without
      // another read.
      const now = changed && toSuggestion(changed);
      if (!now) {
        await refresh();
        return changed ? 'changed' : 'accepted';
      }

      patch(asked, now.id, () => now);
      return 'changed';
    },
    async dismiss(id) {
      wrote(id);
      const sent = await ResultAsync.fromPromise(
        throwOnErr(() =>
          scheduledActionClient.dismissSuggestion({ suggestionId: id })
        ),
        (error) => error
      );
      // A call that failed may still have taken the idea (only its answer
      // was lost). The row waits only for its own feed.
      fireAndForget(refreshIdeas(), 'suggestions.ideas');
      if (sent.isErr()) throw sent.error;
      await refresh();
    },
    async stop(id) {
      wrote(id);
      await throwOnErr(() =>
        scheduledActionClient.stopSuggestionRun({ suggestionId: id })
      );
      await refresh();
    },
    async restore(suggestion) {
      const asked = key();
      const write = wrote(suggestion.id);
      await throwOnErr(() =>
        scheduledActionClient.restoreSuggestion({
          suggestionId: suggestion.id,
        })
      );
      // Restored is open: say so before the read. A dismissed one has left
      // the feed, so it goes back in.
      putBack(asked, suggestion);
      // The row shows open now; the read that follows doesn't hold it.
      fireAndForget(refreshKeeping(asked, suggestion, write), 'suggestions');
      // Readers hear of the patch on the next notify; resolving after it
      // means a caller that drops its own copy of the row never leaves a gap.
      await new Promise<void>((resolve) => notifyManager.schedule(resolve));
    },
    viewed: () =>
      fireAndForget(
        // Sent as the page goes away, it must outlive it.
        throwOnErr(() =>
          scheduledActionClient.recordSuggestionsViewed({ keepalive: true })
        ),
        'suggestions.viewed'
      ),
  };
}
