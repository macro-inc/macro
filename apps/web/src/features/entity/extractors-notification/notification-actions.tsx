import { useMaybeSoup } from '@app/features/next-soup/soup-context';
import { restoreSoupFocus } from '@app/features/next-soup/utils';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg?component-solid';
import { Telemetry } from '@macro-inc/observability';
import type { NotificationStack, UnifiedNotification } from '@notifications';
import {
  executeMarkNotificationsDone,
  getAllNotificationsFromGroup,
  setDoneOverride,
} from '@notifications';
import {
  bulkMarkNotificationsAsDone,
  bulkMarkNotificationsAsUndone,
} from '@queries/notification/user-notifications';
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

type MarkStackDoneContext = {
  /** Settles once the done lands (true) or fails (false). */
  written: Promise<boolean>;
  finish: (written: boolean) => void;
  /** Shows the stack again when the done fails. */
  rollback: () => void;
  handle?: UndoHandle;
};

function createMarkStackDoneContext(
  notificationIds: string[]
): MarkStackDoneContext {
  let finish!: (written: boolean) => void;
  const written = new Promise<boolean>((resolve) => {
    finish = resolve;
  });
  const rollback = setDoneOverride(notificationIds, true);
  return { written, finish, rollback };
}

export const reportNotificationActionError = (error: unknown) =>
  Telemetry.error(error, { surface: 'notifications' });

export function useNotificationStackActions(props: NotificationActionsProps) {
  const notificationSource = useGlobalNotificationSource();
  const soup = useMaybeSoup();
  const { pushUndo } = useMutationUndoContext();

  // Announced as the stack hides, like list rows: Undo shows it again at
  // once and reverses the done on the server once the done has landed.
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
              if (props.entityId) soup?.focus.set(props.entityId);
              fireAndForget(restoreSoupFocus(props.entityId), 'notifications');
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
        const restore = setDoneOverride(ids, false);
        if (!(await context.written)) {
          restore.release();
          return;
        }
        try {
          await bulkMarkNotificationsAsUndone(ids);
        } catch (err) {
          restore();
          throw err;
        }
      },
      redo: () => executeMarkNotificationsDone(ids),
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
