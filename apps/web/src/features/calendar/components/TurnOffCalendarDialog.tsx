import { inEnglishWhen, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useDisableCalendarMutation } from '@queries/email/link';
import { Button, Dialog, Panel } from '@ui';
import { Show } from 'solid-js';

const ADDRESS_MARK = '\u0000';

/** The inbox a turn-off confirmation is about. */
export interface TurnOffCalendarTarget {
  linkId: string;
  emailAddress: string;
}

/**
 * Confirms turning calendar off for one inbox and runs the disable. Shared by
 * the connected-accounts settings row and the calendar view's settings menu so
 * both entry points remove the same thing and describe it the same way.
 *
 * Rendered with a `null` target while closed; callers hold the target signal.
 */
export function TurnOffCalendarDialog(props: {
  target: TurnOffCalendarTarget | null;
  onClose: () => void;
  /**
   * Element to return focus to when the confirmation closes, for entry points
   * whose opener (such as a menu item) unmounts before the dialog closes.
   * Defaults to whatever held focus when it opened.
   */
  returnFocus?: () => HTMLElement | undefined;
  /** For a settings page that isn't translated yet. */
  english?: boolean;
}) {
  const say = (read: () => string) => inEnglishWhen(props.english, read);
  const disableCalendar = useDisableCalendarMutation({
    onSuccess: () => {
      props.onClose();
    },
    onError: () => toast.failure(say(() => t('calendar.turnOffFailed'))),
  });
  // The address stands out in the sentence, wherever the language puts it.
  const description = () => {
    const emailAddress = props.target?.emailAddress ?? '';
    const [before = '', after = ''] = say(() =>
      t('calendar.turnOffDescription', { email: ADDRESS_MARK })
    ).split(ADDRESS_MARK);
    return { before, emailAddress, after };
  };

  const confirm = () => {
    const target = props.target;
    if (!target || disableCalendar.isPending) return;
    disableCalendar.mutate(target.linkId);
  };

  // Callers open this from a signal, so Kobalte has no trigger to give the
  // keyboard back to: return it to the caller's target or whatever held it
  // when the dialog opened.
  let opener: HTMLElement | undefined;
  const rememberOpener = () => {
    const active = document.activeElement;
    opener =
      active instanceof HTMLElement && active !== document.body
        ? active
        : undefined;
  };
  const returnToOpener = (event: Event) => {
    const target = props.returnFocus?.() ?? opener;
    opener = undefined;
    if (!target?.isConnected) return;
    event.preventDefault();
    queueMicrotask(() => {
      if (target.isConnected && !target.matches(':disabled')) {
        target.focus({ preventScroll: true });
      }
    });
  };

  return (
    <Dialog
      open={props.target !== null}
      onOpenChange={(open) => {
        if (!open && !disableCalendar.isPending) props.onClose();
      }}
      onOpenAutoFocus={rememberOpener}
      onCloseAutoFocus={returnToOpener}
      position="center"
      class="w-120"
    >
      <Panel depth={2} class="rounded-xl">
        <Panel.Header class="px-6">
          <Dialog.Title class="text-ink text-sm font-semibold">
            {say(() => t('calendar.turnOffTitle'))}
          </Dialog.Title>
        </Panel.Header>
        <Panel.Body class="p-6 font-sans flex flex-col gap-3">
          <Dialog.Description class="text-ink-muted text-sm/tight font-normal">
            {description().before}
            <span class="text-ink">{description().emailAddress}</span>
            {description().after}
          </Dialog.Description>
          <Show when={disableCalendar.isPending}>
            <p role="status" class="text-sm text-ink-muted">
              {say(() => t('calendar.turnOffPending'))}
            </p>
          </Show>
          <div class="pt-3 justify-end items-center gap-3 inline-flex">
            <Button
              variant="ghost"
              onClick={props.onClose}
              disabled={disableCalendar.isPending}
            >
              {say(() => t('common.cancel'))}
            </Button>
            <Button
              variant="secondary"
              onClick={confirm}
              disabled={disableCalendar.isPending}
            >
              {disableCalendar.isPending
                ? say(() => t('calendar.turnOffConfirming'))
                : say(() => t('calendar.turnOffConfirm'))}
            </Button>
          </div>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
