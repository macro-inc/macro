import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableEmailDraftReply } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { createBrowserOfflineSignal } from '@core/util/connectivity';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import {
  useDraftReplyMutation,
  useDraftReplyOriginsQuery,
  useDraftReplyWriting,
} from '@queries/email/draft-reply';
import {
  type Accessor,
  createEffect,
  createSignal,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import { DraftOriginBar } from '../suggestions/components/draft-origin-bar';
import type {
  DraftReplyState,
  EmailThreadDraftReply,
} from './context/email-thread-view-context';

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
  const userId = useUserId();
  let mounted = true;
  onCleanup(() => {
    mounted = false;
  });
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

  const [requestState, setRequestState] = createSignal<{
    threadId: string;
    userId: string | undefined;
    state: DraftReplyState;
  }>();
  const state = (): DraftReplyState => {
    const request = requestState();
    if (
      !request ||
      request.threadId !== options.threadId() ||
      request.userId !== userId()
    )
      return { phase: 'closed' };
    return request.state;
  };
  const setState = (state: DraftReplyState) =>
    setRequestState({ threadId: options.threadId(), userId: userId(), state });
  const draft = () => {
    if (!available() || writing() || offline()) return;
    setState({ phase: 'editing', instruction: '' });
  };
  const submit = (instruction: string) => {
    if (!available() || writing() || offline()) return;
    const threadId = options.threadId();
    const user = userId();
    setState({ phase: 'writing', instruction });
    mutation.mutate(
      { threadId, refetchThread: options.refresh, input: { instruction } },
      {
        onSuccess: (result) => {
          if (!mounted || options.threadId() !== threadId || userId() !== user)
            return;
          setState({ phase: 'closed' });
          const draftId = result.draft_id;
          if (result.outcome !== 'skipped' && draftId)
            setSaved((ids) => [...ids, draftId]);
          if (result.outcome === 'existing')
            toast.alert(t('emailThread.draftReplyExists'));
        },
        onError: () => {
          if (mounted && options.threadId() === threadId && userId() === user)
            setState({ phase: 'error', instruction });
        },
      }
    );
  };
  const rewrite = async (instruction: string, currentDraft: string) => {
    if (!available() || writing() || offline()) return;
    const user = userId();
    const threadId = options.threadId();
    const result = await catchToResult(
      async () =>
        await mutation.mutateAsync({
          threadId: options.threadId(),
          refetchThread: options.refresh,
          input: { instruction, current_draft: currentDraft },
        })
    );
    // An older email service may ignore the optional request body. Never
    // replace the person's text unless it explicitly answered a rewrite.
    if (
      !mounted ||
      userId() !== user ||
      options.threadId() !== threadId ||
      result.isErr() ||
      result.value.outcome !== 'rewritten'
    )
      return;
    return result.value.text ?? undefined;
  };

  const capability: EmailThreadDraftReply = {
    available,
    writing,
    offline,
    draft,
    saved,
    state,
    submit,
    cancel: () => setState({ phase: 'closed' }),
    rewrite,
  };

  /**
   * The footer for a reply draft Macro wrote, else `fallback`. Its Rewrite
   * opens the inline instruction row in the mounted composer.
   */
  const renderOrigin = (
    draftId: string,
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
          }}
        />
      </Show>
    );
  };

  return { capability, renderOrigin };
}
