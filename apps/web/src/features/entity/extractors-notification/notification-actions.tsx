import { useMaybeSoup } from '@app/features/next-soup/soup-context';
import { restoreSoupFocus } from '@app/features/next-soup/utils';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg?component-solid';
import { Telemetry } from '@macro-inc/observability';
import type { NotificationStack, UnifiedNotification } from '@notifications';
import {
  executeMarkNotificationsDone,
  executeMarkNotificationsUndone,
  getAllNotificationsFromGroup,
  setDoneOverride,
} from '@notifications';
import { bulkMarkNotificationsAsDone } from '@queries/notification/user-notifications';
import { type UndoHandle, useMutationUndoContext } from '@queries/undo';
import { useMutation } from '@tanstack/solid-query';

interface NotificationActionsProps {
  stack: NotificationStack;
  entityId?: string;
  onMarkAsRead?: () => void;
}

interface SingleNotificationActionsProps {
  notification: UnifiedNotification;
  onMarkAsDone?: () => void;
  onMarkAsRead?: () => void;
}

type MarkStackDoneVariables = { notificationIds: string[] };

type PendingStackWrite = {
  /** Settles once the latest done or redo lands (true) or fails (false). */
  written: Promise<boolean>;
  finish: (written: boolean) => void;
};

type MarkStackDoneContext = PendingStackWrite & {
  /** Shows the stack again when the done fails. */
  rollback: () => void;
  handle?: UndoHandle;
};

function createPendingStackWrite(): PendingStackWrite {
  let finish!: (written: boolean) => void;
  const written = new Promise<boolean>((resolve) => {
    finish = resolve;
  });
  return { written, finish };
}

function createMarkStackDoneContext(
  notificationIds: string[]
): MarkStackDoneContext {
  const rollback = setDoneOverride(notificationIds, true);
  return { ...createPendingStackWrite(), rollback };
}

export const reportNotificationActionError = (error: unknown) =>
  Telemetry.error(error, { surface: 'notifications' });

export function useNotificationStackActions(props: NotificationActionsProps) {
  const notificationSource = useGlobalNotificationSource();
  const soup = useMaybeSoup();
  const { pushUndo } = useMutationUndoContext();

  // Announced as the stack hides, like list rows. An Undo before the done
  // lands shows the stack and sends the undone write only once the done has
  // landed, so it can never overtake a later Done of the same stack.
  const registerUndo = (
    variables: MarkStackDoneVariables,
    context: MarkStackDoneContext
  ) => {
    const ids = variables.notificationIds;
    let toastId: number | undefined;
    let disposed = false;
    const dismiss = () => {
      if (toastId !== undefined) toast.dismiss(toastId);
    };

    const restoreFocus = () => {
      if (props.entityId) soup?.focus.set(props.entityId);
      fireAndForget(restoreSoupFocus(props.entityId), 'notifications');
    };

    const showToast = () => {
      if (disposed) return;
      toastId = toast.success('Marked as done', {
        dismissStyle: 'icon',
        actionLayout: 'inline',
        actions: [
          {
            label: 'Undo',
            icon: ArrowCounterClockwise,
            onClick: () => {
              fireAndForget(
                handle.undo({
                  onError: () => toast.failure('Failed to undo'),
                }),
                'notifications'
              );
            },
          },
        ],
        duration: 10_000,
        stack: true,
        hideOnMobile: true,
      });
    };

    const stackHandle = pushUndo({
      label: 'Mark Done',
      undo: async () => {
        dismiss();
        const splitAtUndo = globalSplitManager()?.activeSplitId();
        if (!(await context.written)) return;
        // The stack shows again as the undone write starts, so focus finds it.
        // Someone who moved to another split while the done was pending keeps
        // their focus there.
        const undone = executeMarkNotificationsUndone(ids);
        if (globalSplitManager()?.activeSplitId() === splitAtUndo) {
          restoreFocus();
        }
        await undone;
      },
      redo: async () => {
        const write = createPendingStackWrite();
        context.written = write.written;
        try {
          await executeMarkNotificationsDone(ids);
        } catch (err) {
          dismiss();
          write.finish(false);
          throw err;
        }
        write.finish(true);
      },
      redoAppliesAtOnce: true,
      onRedone: showToast,
    });
    const handle: UndoHandle = {
      ...stackHandle,
      dispose: () => {
        disposed = true;
        stackHandle.dispose();
        dismiss();
      },
    };
    context.handle = handle;
    showToast();
  };

  const mutation = useMutation<
    void,
    Error,
    MarkStackDoneVariables,
    MarkStackDoneContext
  >(() => ({
    onMutate: (variables) => {
      const context = createMarkStackDoneContext(variables.notificationIds);
      registerUndo(variables, context);
      return context;
    },
    mutationFn: (variables) =>
      bulkMarkNotificationsAsDone(variables.notificationIds),
    onSuccess: (_data, _variables, context) => context?.finish(true),
    onError: (_err, _variables, context) => {
      context?.handle?.dispose();
      context?.rollback();
      context?.finish(false);
      toast.failure('Failed to mark as done');
    },
  }));

  const markStackAsDone = () => {
    const notifications = getAllNotificationsFromGroup(props.stack);
    mutation.mutate({ notificationIds: notifications.map((n) => n.id) });
  };

  const markStackAsRead = async () => {
    const notifications = getAllNotificationsFromGroup(props.stack);
    await notificationSource.bulkMarkAsRead(notifications);
    props.onMarkAsRead?.();
  };

  return { markStackAsDone, markStackAsRead };
}

export function useNotificationActions(props: SingleNotificationActionsProps) {
  const notificationSource = useGlobalNotificationSource();

  const markAsDone = async () => {
    await notificationSource.markAsDone(props.notification);
    props.onMarkAsDone?.();
  };

  const markAsRead = async () => {
    await notificationSource.markAsRead(props.notification);
    props.onMarkAsRead?.();
  };

  return { markAsDone, markAsRead };
}
