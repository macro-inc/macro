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
} from '@queries/email/draft-reply';
import {
  type Accessor,
  createEffect,
  createSignal,
  type JSX,
  Show,
} from 'solid-js';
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
          if (result.outcome !== 'skipped' && draftId)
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

  const capability: EmailThreadDraftReply = {
    available,
    writing,
    offline,
    draft,
    saved,
  };

  /**
   * The footer for a reply draft Macro wrote, else `fallback`. Its Rewrite
   * calls `actions.onRewrite` first, so the reply follows the agent session.
   */
  const renderOrigin = (
    draftId: string,
    thread: Accessor<{ id: string; name: string }>,
    actions: { onRewrite: () => void },
    fallback: JSX.Element
  ) => {
    // Origins read before this draft showed may not list it yet: one written
    // ahead of time lands while the thread is open, or after they were cached.
    const shownAt = Date.now();
    createEffect(() => {
      if (!origins.isSuccess || origins.isFetching || origin(draftId)) return;
      if (origins.dataUpdatedAt < shownAt)
        fireAndForget(origins.refetch(), 'email-draft-reply-origins');
    });
    return (
      <Show when={origin(draftId)} fallback={fallback}>
        <DraftOriginBar
          onRewrite={() => {
            actions.onRewrite();
            rewriteDraftReply(thread());
          }}
        />
      </Show>
    );
  };

  return { capability, renderOrigin };
}
