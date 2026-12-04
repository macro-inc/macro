import { useListNavigationHotkeys } from '@app/components/entity-detail/use-list-navigation-hotkeys';
import { displaySubject } from '@app/features/email-compose/core/subject-text';
import type { EmailThreadHost } from '@app/features/email-thread/context/email-thread-context';
import { createEmailThreadSource } from '@app/features/email-thread/queries/thread-source';
import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { createSearchParams, useRouteParams } from '@app/lib/split-router';
import { usePending } from '@app/observability/flow';
import { emailThreadRoute } from '@app/routes/routes';
import { EmailThreadLoadGate } from '@block-email/component/EmailThreadLoadGate';
import { registerEmailHotkeys } from '@block-email/util/emailHotkeys';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { SidePanel } from '@components/app/side-panel';
import { SplitLayoutContext } from '@components/app/split-layout/context';
import { useEntryState } from '@components/app/split-layout/entry-state';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import {
  useCanAutofocusSplitContent,
  useSplitDisplayName,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import { createSplitAutofocus } from '@components/app/split-layout/utils/createSplitAutofocus';
import { toEntityLoadError } from '@core/component/EntityLoadGate';
import { TOKENS } from '@core/hotkey/tokens';
import { registerScopeSignalHotkey } from '@core/hotkey/utils';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildEntityData } from '@entity';
import { useThreadQuery } from '@queries/email/thread';
import { representativeThreadMessage } from '@queries/email/thread-subject';
import {
  createEffect,
  createMemo,
  type JSX,
  onCleanup,
  Show,
  untrack,
  useContext,
} from 'solid-js';
import { threadBackStepsThroughHistory } from '../core/thread-back';
import { emailDetailSearch } from '../email-route';
import { useEmailView } from '../email-view-context';
import { useEmailReaderPane } from '../reader-pane';
import type { EmailThreadTarget } from '../types';
import { useEmailDetailListNavigation } from '../use-email-detail-list-navigation';
import { EmailDetail } from '../views/email-detail';
import { MobileEmailDetail } from '../views/mobile/email-detail';

export function EmailDetailView(props: {
  thread: EmailThreadTarget;
  targetMessageId?: string;
  targetRequest?: string;
}) {
  const {
    closeThread,
    selectedThread,
    threadFocusRequest,
    requestThreadFocus,
    openedFromList,
  } = useEmailView();
  const panel = useSplitPanelOrThrow();
  // In the reading pane the thread keeps its keys in the reader's scope, and
  // Escape hands the keyboard back to the list instead of closing it.
  const pane = useEmailReaderPane();
  const keyScope = pane?.hotkeyScope ?? panel.splitHotkeyScope;
  const notificationSource = useGlobalNotificationSource();
  const canAutofocus = useCanAutofocusSplitContent();
  const threadId = () => props.thread.id;
  const threadQuery = useThreadQuery(threadId, () => ({
    enabled: !!threadId(),
  }));
  // The route keys this view to one thread.
  const phaseAttributes = { 'email.thread_id': threadId() };
  usePending(
    'email.thread.identity',
    () => threadQuery.isResolvingIdentity,
    phaseAttributes
  );
  // The thread phase covers the lookup too, so the view's flow stays open
  // from the lookup's answer to the thread request it starts.
  usePending(
    'email.thread',
    () => threadQuery.isResolvingIdentity || threadQuery.isLoading,
    phaseAttributes
  );
  const source = createEmailThreadSource(threadId, threadQuery);
  const threadData = source.thread;
  const title = () => {
    const thread = threadData();
    return (
      (thread &&
        displaySubject(
          representativeThreadMessage(thread.messages)?.subject
        )) ||
      (props.thread.fallbackName &&
        displaySubject(props.thread.fallbackName)) ||
      'Email'
    );
  };
  useSplitDisplayName(title);
  const commandEntity = createMemo(() => {
    if (!threadQuery.isSuccess) return undefined;
    const thread = threadData();
    if (!thread) return undefined;
    return buildEntityData({
      id: thread.db_id,
      name: displaySubject(
        representativeThreadMessage(thread.messages)?.subject
      ),
      blockName: 'email',
      isRead: thread.is_read,
      done: !thread.inbox_visible,
    });
  });
  const splitManager = useContext(SplitLayoutContext)?.manager;
  // Native Back closes the front pane, so there what came before the thread
  // is the pane behind it, as for the email block.
  const previousContent = (): SplitContent | null => {
    if (!isNativeMobilePlatform()) return panel.handle.previousContent();
    const splits = splitManager?.splits() ?? [];
    const index = splits.findIndex((split) => split.id === panel.handle.id);
    return index > 0 ? splits[index - 1].content : null;
  };
  // A native pane with nothing earlier closes, as native Back does. Elsewhere
  // an entry Back can't reach (shown in another split) leaves for the list.
  const stepBack = () => {
    if (panel.handle.canGoBack()) panel.handle.goBack();
    else if (isNativeMobilePlatform()) panel.handle.close();
    else closeThread();
  };
  const back = () => {
    if (threadBackStepsThroughHistory(previousContent())) {
      stepBack();
      return;
    }
    closeThread();
  };
  // The reading pane's cursor replaces Mail's history entry, so whether Mail's
  // list opened the thread is kept on its own entry: read once as it mounts,
  // since the list also records threads it opens beside, and back on Back and
  // Forward.
  const [listOpened, setListOpened] = useEntryState<string | undefined>(
    'email.listOpenedThread',
    { default: undefined }
  );
  if (untrack(() => openedFromList()?.id === threadId())) {
    setListOpened(threadId());
    // A remount without navigating (the pane folding as a split opens
    // beside it) would otherwise lose it before the entry is next captured.
    panel.handle.captureEntryState();
  }
  // Only a thread reached from Mail is part of Mail's list: its step keys and
  // controls, the step after Done or a reminder, and the row an undone Trash
  // returns to. One opened from anywhere else stays out of that list, as a
  // task opened from Search does, and every way out of it steps back.
  const reachedFromMail = createMemo(
    () =>
      listOpened() === threadId() ||
      !threadBackStepsThroughHistory(previousContent())
  );
  const leave = () => {
    if (reachedFromMail()) closeThread();
    else stepBack();
  };
  // The Trash closes the thread. Beside the list, the list takes back the
  // keyboard the thread had, as it does on Escape.
  const closeTrashed = () => {
    const toList = reachedFromMail();
    leave();
    if (toList && !isTouchDevice()) pane?.focusList();
  };
  const returnToRow = (restoredId: string, undone: Promise<void>) => {
    if (reachedFromMail()) listNavigation.returnToRow(restoredId, undone);
  };
  useBlockEntityCommands({
    id: props.thread.id,
    scopeId: keyScope,
    resolveEntity: commandEntity,
    onDeleted: closeTrashed,
    onTrashUndone: ([email], undone) => {
      if (email) returnToRow(email.id, undone);
    },
    onEmailReminderSaved: () => afterReminderSaved(),
    extraFavoriteHotkey: { hotkey: 's', hotkeyToken: TOKENS.email.star },
    extraMuteHotkey: { hotkey: 'shift+m', hotkeyToken: TOKENS.email.mute },
  });

  let container: HTMLDivElement | undefined;
  const focusContainer = () => container?.focus({ preventScroll: true });
  createSplitAutofocus({
    element: () => container ?? null,
    enabled: () => canAutofocus && panel.isPanelActive() && !isTouchDevice(),
  });
  createEffect(() => {
    if (threadFocusRequest() !== props.thread.id) return;
    requestThreadFocus(undefined);
    focusContainer();
  });
  const listNavigation = useEmailDetailListNavigation(threadId);
  const mailListNavigation = () =>
    reachedFromMail() ? listNavigation : undefined;
  const hotkeyScope = () => keyScope;
  // The rendered thread's own Escape step, while it is on screen.
  let cancelThread: (() => boolean) | undefined;
  // Registered here rather than with the thread's keys so Escape still goes
  // back to the list when the thread failed to load and never rendered.
  registerScopeSignalHotkey(hotkeyScope, {
    hotkey: 'escape',
    description: 'Collapse message or back to list',
    // Escape unwinds thread state first (reply, expanded body, focused
    // message). Once nothing is left to unwind it goes back to the list
    // this thread was opened from.
    keyDownHandler: () => {
      if (cancelThread?.()) return true;
      (pane?.focusList ?? back)();
      return true;
    },
    hotkeyToken: TOKENS.email.cancelReply,
    hide: true,
  });
  const host: EmailThreadHost = {
    returnToList: leave,
    get listNavigation() {
      return mailListNavigation();
    },
    focusContainer,
    targetMessageId: () => props.targetMessageId,
    targetRequest: () => props.targetRequest,
    isActive: panel.isPanelActive,
    registerKeyboard: (handlers) => {
      registerEmailHotkeys(hotkeyScope(), handlers);
      registerScopeSignalHotkey(hotkeyScope, {
        hotkey: 'enter',
        description: 'Reply all to message',
        keyDownHandler: handlers.activate,
        hotkeyToken: TOKENS.block.focus,
        hide: true,
      });
      cancelThread = handlers.cancel;
      onCleanup(() => {
        if (cancelThread === handlers.cancel) cancelThread = undefined;
      });
    },
  };
  useListNavigationHotkeys({
    scopeId: keyScope,
    enabled: () =>
      reachedFromMail() &&
      panel.isPanelActive() &&
      selectedThread()?.id === props.thread.id,
    navigation: listNavigation,
    arrowKeys: true,
  });
  const loadResult = {
    data: threadData,
    error: () =>
      threadQuery.isError ? toEntityLoadError(threadQuery.error) : undefined,
    isPending: () => threadQuery.isLoading,
  };

  const afterReminderSaved = async () => {
    await mailListNavigation()?.afterReminderSaved?.();
  };
  const threadFrame = (thread: () => JSX.Element) => (
    <div ref={container} class="relative min-h-0 min-w-0 flex-1" tabIndex={-1}>
      <EmailThreadLoadGate
        isLocalDraft={source.isLocalDraft()}
        result={loadResult}
        notificationSource={notificationSource}
        threadId={props.thread.id}
        onRetry={() => fireAndForget(threadQuery.refetch(), 'email-view')}
      >
        {thread()}
      </EmailThreadLoadGate>
    </div>
  );

  return (
    <SidePanel.Root floating defaultOpen={false}>
      <Show
        when={isTouchDevice()}
        fallback={
          <EmailDetail
            title={title()}
            threadId={threadId}
            source={source}
            host={host}
            listNavigation={mailListNavigation()}
            inReadingPane={!!pane}
            hotkeyScope={keyScope}
            onBack={back}
            onClose={leave}
            onTrashed={closeTrashed}
            onTrashUndone={returnToRow}
            onEmailReminderSaved={afterReminderSaved}
            frame={threadFrame}
          />
        }
      >
        <MobileEmailDetail
          title={title()}
          threadId={threadId}
          source={source}
          host={host}
          list={{
            onMarkedUnread: leave,
            onDeleted: leave,
            get listNavigation() {
              return mailListNavigation();
            },
            onEmailReminderSaved: afterReminderSaved,
          }}
          frame={threadFrame}
        />
      </Show>
    </SidePanel.Root>
  );
}

export function EmailDetailRouteView() {
  const params = useRouteParams(emailThreadRoute);
  const [search] = createSearchParams(emailDetailSearch);

  return (
    <EmailDetailView
      thread={{ id: params.threadId }}
      targetMessageId={search.messageId || undefined}
      targetRequest={search.seek}
    />
  );
}
