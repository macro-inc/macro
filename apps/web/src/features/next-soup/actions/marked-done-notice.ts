import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg?component-solid';

/** The open "Marked as done" notice and the done it stands for. */
let shown: { toastId: number; owner: object } | undefined;

const NOTICE = {
  dismissStyle: 'icon',
  actionLayout: 'inline',
  duration: 3_000,
  stack: true,
  hideOnMobile: true,
} as const;

export type MarkedDoneNotice = {
  /** Shows this done in the notice, in place of the done it showed. */
  show: (message: string) => void;
  /** Shows a done that only partly applied, as a notice of its own. */
  alert: (message: string) => void;
  /** Takes down this done's notice; one that now shows a later done stays. */
  dismiss: () => void;
};

/**
 * One done's part in the app's single "Marked as done" notice. A run of
 * dones, from any list, keeps one notice that each done changes in place, so
 * its Undo is always the latest done's and nothing queues behind it; Cmd+Z
 * walks back through the earlier ones on the undo stack.
 */
export function createMarkedDoneNotice(undo: () => void): MarkedDoneNotice {
  const owner = {};
  let alertId: number | undefined;
  const actions = () => [
    {
      label: t('entityActions.undo'),
      icon: ArrowCounterClockwise,
      onClick: undo,
      keepFocus: true,
    },
  ];

  return {
    show: (message) => {
      // Behind a later toast, the notice would change out of sight: open a
      // fresh one in front instead.
      const inPlace =
        shown && toast.isNewest(shown.toastId) ? shown.toastId : undefined;
      if (shown && inPlace === undefined) toast.dismiss(shown.toastId);
      const toastId = toast.success(message, {
        ...NOTICE,
        actions: actions(),
        replace: inPlace,
        onDismiss: () => {
          if (shown?.owner === owner) shown = undefined;
        },
      });
      if (toastId !== undefined) shown = { toastId, owner };
    },
    alert: (message) => {
      alertId = toast.alert(message, { ...NOTICE, actions: actions() });
    },
    dismiss: () => {
      if (alertId !== undefined) toast.dismiss(alertId);
      alertId = undefined;
      if (shown?.owner !== owner) return;
      toast.dismiss(shown.toastId);
      shown = undefined;
    },
  };
}
