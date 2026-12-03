import { markEmailReadOnOpen } from '@app/preferences/email-read-on-open';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  useMarkThreadAsSeenMutation,
  useMarkThreadAsUnreadMutation,
} from '@queries/email/thread';
import type { Accessor } from 'solid-js';
import { createEffect, createMemo, createSignal, on } from 'solid-js';
import type { EmailThreadCommands } from './context/email-thread-context';
import type { EmailThread } from './core/email-thread';

export function createThreadReadAdapter(
  threadId: Accessor<string>,
  threadSource: Accessor<EmailThread | undefined>
): Pick<
  EmailThreadCommands,
  | 'markThreadUnread'
  | 'markThreadRead'
  | 'markArrivalSeen'
  | 'isThreadMarkedUnread'
  | 'isThreadMarkedRead'
> {
  const markSeenMutation = useMarkThreadAsSeenMutation();
  // Its own instance, as the open-time mark has: the reader's toggles keep
  // their callbacks and are not refused while an arrival is marked.
  const arrivalSeenMutation = useMarkThreadAsSeenMutation();

  // The source also updates when the current thread's own write changes it.
  const currentThreadId = createMemo(threadId);
  // EmailReadMarker reads "Mark as read when opened" once, as the thread
  // opens, so a change while it is open applies from the next thread.
  const readOnOpen = createMemo(on(currentThreadId, markEmailReadOnOpen));

  // Viewing a thread marks it read (EmailReadMarker), so each thread starts
  // with the toggle offering Mark Unread. With "Mark as read when opened" off,
  // the thread's own read state decides: a toggle shows at once and gives way
  // when that state next changes, as the write lands or rolls back, or a new
  // message arrives. `sourceChanges` counts those changes, and a toggle holds
  // only while the count it was made at still stands.
  const sourceUnread = createMemo(() => threadSource()?.is_read === false);
  const sourceChanges = createMemo<number>((count) => {
    sourceUnread();
    return count + 1;
  }, 0);
  const [unreadToggle, setUnreadToggle] = createSignal<{
    unread: boolean;
    sourceChanges: number;
  }>();
  const toggleUnread = (unread: boolean) =>
    setUnreadToggle({ unread, sourceChanges: sourceChanges() });
  const threadMarkedUnread = () => {
    const toggle = unreadToggle();
    if (readOnOpen()) return toggle?.unread ?? false;

    if (toggle && toggle.sourceChanges === sourceChanges()) {
      return toggle.unread;
    }
    return sourceUnread();
  };
  const [threadMarkedRead, setThreadMarkedRead] = createSignal(false);

  // A queued refusal can arrive after a later toggle.
  let readToggleVersion = 0;
  let unreadWriteVersion = 0;
  createEffect(
    on(currentThreadId, () => {
      readToggleVersion += 1;
      setUnreadToggle(undefined);
      setThreadMarkedRead(false);
    })
  );

  const showUnreadSuccess = () => {
    toast.success('Marked as unread', {
      duration: 3_000,
      stack: true,
      hideOnMobile: true,
    });
  };
  const showUnreadFailure = (unreadThreadId: string, version: number) => {
    if (threadId() === unreadThreadId && readToggleVersion === version) {
      toggleUnread(false);
    }
    toast.failure('Failed to mark as unread');
  };
  // The inline thread can close before the write settles. Queue admission
  // releases the toggle while the cache still owns the network request.
  const markUnreadMutation = useMarkThreadAsUnreadMutation(
    {
      onSuccess: (result, { threadId: unreadThreadId }) => {
        if (result.kind === 'committed') {
          showUnreadSuccess();
          return;
        }
        if (!result.settlement) return;
        const version = unreadWriteVersion;
        fireAndForget(
          (async () => {
            const settlement = await result.settlement;
            if (settlement === 'committed') showUnreadSuccess();
            if (settlement === 'permanently-failed') {
              showUnreadFailure(unreadThreadId, version);
            }
          })(),
          'email-thread'
        );
      },
      onError: (_error, { threadId: unreadThreadId }) => {
        showUnreadFailure(unreadThreadId, unreadWriteVersion);
      },
    },
    { observeQueuedSettlement: true }
  );

  const markThreadUnread = () => {
    const thread = threadSource();
    if (!thread?.db_id) return false;
    if (threadMarkedUnread()) return false;
    // A toggle mid-flight would race the pending request; ignore it.
    if (markUnreadMutation.isPending || markSeenMutation.isPending) {
      return false;
    }

    readToggleVersion += 1;
    unreadWriteVersion = readToggleVersion;
    toggleUnread(true);
    setThreadMarkedRead(false);
    markUnreadMutation.mutate({ threadId: thread.db_id });
    return true;
  };

  const markThreadRead = () => {
    const thread = threadSource();
    if (!thread?.db_id) return false;
    if (!threadMarkedUnread()) return false;
    // A toggle mid-flight would race the pending request; ignore it.
    if (markUnreadMutation.isPending || markSeenMutation.isPending) {
      return false;
    }

    const readThreadId = thread.db_id;
    readToggleVersion += 1;
    const version = readToggleVersion;
    toggleUnread(false);
    setThreadMarkedRead(true);
    markSeenMutation.mutate(
      { threadId: readThreadId, unread: true },
      {
        onSuccess: () => {
          toast.success('Marked as read', {
            duration: 3_000,
            stack: true,
            hideOnMobile: true,
          });
        },
        onError: () => {
          if (threadId() === readThreadId && readToggleVersion === version) {
            toggleUnread(true);
            setThreadMarkedRead(false);
          }
          toast.failure('Failed to mark as read');
        },
      }
    );
    return true;
  };

  const markArrivalSeen = () => {
    const thread = threadSource();
    if (!thread?.db_id || !readOnOpen()) return false;
    if (unreadToggle()?.unread || markUnreadMutation.isPending) return false;
    arrivalSeenMutation.mutate({
      threadId: thread.db_id,
      unread: thread.is_read === false,
    });
    return true;
  };

  return {
    markThreadUnread,
    markThreadRead,
    markArrivalSeen,
    isThreadMarkedUnread: threadMarkedUnread,
    isThreadMarkedRead: threadMarkedRead,
  };
}
