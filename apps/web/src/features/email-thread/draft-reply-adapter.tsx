import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableEmailDraftReply } from '@core/constant/featureFlags';
import { createBrowserOfflineSignal } from '@core/util/connectivity';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import {
  draftReplyHitUsageLimit,
  useDraftReplyMutation,
  useDraftReplyOriginsQuery,
  useDraftReplyWriting,
  useMarkDraftReplyOpenedMutation,
} from '@queries/email/draft-reply';
import { type Accessor, createSignal, type JSX, onMount, Show } from 'solid-js';
import { DraftOriginBar } from '../suggestions/components/draft-origin-bar';
import { rewriteDraftReply } from '../suggestions/draft-origin';
import type { EmailThreadDraftReply } from './context/email-thread-view-context';

/**
 * Draft reply for one thread view, over its queries. `owned` is whether the
 * thread is in one of the person's own inboxes; `refresh` reads the thread
 * again so a saved draft reaches its reply box.
 */
export function createDraftReplyAdapter(options: {
  threadId: Accessor<string>;
  owned: Accessor<boolean>;
  refresh: () => Promise<void>;
}) {
  const flag = useFeatureFlag(enableEmailDraftReply);
  const available = () => flag().enabled && options.owned();
  const origins = useDraftReplyOriginsQuery(options.threadId, available);
  const mutation = useDraftReplyMutation(options.threadId);
  const writing = useDraftReplyWriting(options.threadId);
  const markOpened = useMarkDraftReplyOpenedMutation();
  const offline = createBrowserOfflineSignal();
  const [saved, setSaved] = createSignal<readonly string[]>([]);

  const origin = (draftId: string) =>
    origins.isSuccess
      ? origins.data.find((found) => found.draft_id === draftId)
      : undefined;

  const draft = () => {
    if (!available() || writing() || offline()) return;
    mutation.mutate(
      { threadId: options.threadId(), refetchThread: options.refresh },
      {
        onSuccess: (result) => {
          const draftId = result.draft_id;
          if (result.outcome === 'created' && draftId)
            setSaved((ids) => [...ids, draftId]);
          if (result.outcome === 'existing')
            toast.alert(t('emailThread.draftReplyExists'));
        },
        onError: (error) => {
          if (draftReplyHitUsageLimit(error)) return;
          toast.failure(t('emailThread.draftReplyFailed'), {
            actions: [
              {
                label: t('emailThread.draftReplyRetry'),
                icon: ArrowCounterClockwise,
                onClick: draft,
              },
            ],
          });
        },
      }
    );
  };

  // When this view first saw each draft. Origins read before then may not
  // know it yet: a draft written ahead of time lands while the thread is
  // open, or after its origins were cached.
  const firstSeen = new Map<string, number>();
  const seenAt = (draftId: string) => {
    const known = firstSeen.get(draftId);
    if (known !== undefined) return known;
    const now = Date.now();
    firstSeen.set(draftId, now);
    return now;
  };

  const capability: EmailThreadDraftReply = {
    available,
    writing,
    offline,
    draft,
    saved,
    opensItself: (draftId) => {
      const seen = seenAt(draftId);
      if (flag().loading) return undefined;
      if (!available() || origins.isError) return true;
      if (origins.isPending) return undefined;
      const found = origin(draftId);
      if (found) return !(found.trigger === 'ahead' && !found.opened);
      if (origins.isFetching) return undefined;
      if (origins.dataUpdatedAt < seen) {
        fireAndForget(origins.refetch(), 'email-draft-reply-origins');
        return undefined;
      }
      return true;
    },
  };

  /** The footer for a reply draft Macro wrote, else `fallback`. */
  const renderOrigin = (
    draftId: string,
    thread: Accessor<{ id: string; name: string }>,
    fallback: JSX.Element
  ) => (
    <Show when={origin(draftId)} fallback={fallback}>
      {(found) => (
        <MacroDraftOrigin
          onShown={() => {
            if (found().trigger === 'ahead' && !found().opened)
              markOpened.mutate({ threadId: options.threadId(), draftId });
          }}
          onRewrite={() => rewriteDraftReply(thread())}
        />
      )}
    </Show>
  );

  return { capability, renderOrigin };
}

/**
 * Suggestions' footer, for a reply draft Macro wrote. Its composer showing
 * it is the person opening it, which settles a draft written ahead of time.
 */
function MacroDraftOrigin(props: { onShown(): void; onRewrite(): void }) {
  onMount(() => props.onShown());
  return <DraftOriginBar onRewrite={props.onRewrite} />;
}
