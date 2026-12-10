import { ConfirmDrawer } from '@components/app/mobile/ConfirmDrawer';
import { isMobile } from '@core/mobile/isMobile';
import { fireAndForget } from '@core/util/fireAndForget';
import { createSignal, type JSX, onCleanup, Show } from 'solid-js';
import { cn } from '../utils/classname';
import { ActionDialogShell } from './ActionDialogShell';
import { Button, type ButtonVariant } from './Button';
import { Dialog, type DialogProps } from './Dialog';
import {
  type ManagedDialogProps,
  type OpenDialogOptions,
  openDialog,
  type PropsSource,
} from './ImperativeDialog';

/** Presentation options for the shared confirmation dialog. */
export type ConfirmDialogDisplayProps = {
  title: JSX.Element;
  /** Dialog copy. `children` is used when `body` is omitted. */
  body?: JSX.Element;
  children?: JSX.Element;
  /** Phone-only artwork above centered copy and a single full-width action.
   * Dismiss with the handle, backdrop, or Escape instead of a cancel button.
   */
  mobileHero?: JSX.Element;
  confirmLabel?: JSX.Element;
  cancelLabel?: JSX.Element;
  tone?: 'default' | 'danger' | 'success';
  /**
   * `false` for a choice the person must make: Escape, the backdrop, a drag
   * and the close button leave it open, and only its two buttons answer it.
   */
  dismissible?: boolean;
  /** What the cancel button does; without it, it closes like Escape. */
  onCancel?: () => void;
  /** Dialog presentation only; the mobile drawer ignores it. */
  position?: DialogProps['position'];
  /** Dialog presentation only; the mobile drawer ignores it. */
  class?: string;
  /** Desktop-only classes for the shared padded body and footer slots. */
  bodyClass?: string;
  footerClass?: string;
  /** Dialog presentation only; the mobile drawer already focuses itself. */
  onOpenAutoFocus?: DialogProps['onOpenAutoFocus'];
  /** Lets the owning surface restore focus after a programmatic confirmation. */
  onCloseAutoFocus?: DialogProps['onCloseAutoFocus'];
};

export type ConfirmDialogProps = ManagedDialogProps &
  ConfirmDialogDisplayProps & {
    onConfirm: () => void;
    pending?: boolean;
    /** Which choice is pending, shown with a spinner: confirm by default. */
    pendingAction?: 'confirm' | 'cancel';
  };

/** Controlled confirmation UI: a dialog on desktop, a drawer on mobile. */
export function ConfirmDialog(props: ConfirmDialogProps) {
  const confirmVariant = (): ButtonVariant => {
    if (props.tone === 'danger') return 'danger';
    if (props.tone === 'success') return 'success';
    return 'primary';
  };
  const cancelPending = () =>
    !!props.pending && props.pendingAction === 'cancel';
  const confirmPending = () => !!props.pending && !cancelPending();
  return (
    <Show
      when={isMobile()}
      fallback={
        <Dialog
          open={props.open}
          onOpenChange={(open) => {
            if (props.pending || props.dismissible === false) return;
            props.onOpenChange(open);
          }}
          onOpenAutoFocus={props.onOpenAutoFocus}
          onCloseAutoFocus={props.onCloseAutoFocus}
          position={props.position ?? 'center'}
          class={cn('w-110', props.class)}
          visibleScrim
        >
          <ActionDialogShell>
            <ActionDialogShell.Body class={props.bodyClass}>
              <ActionDialogShell.Header>
                <ActionDialogShell.Title>{props.title}</ActionDialogShell.Title>
                <ActionDialogShell.Description as="div">
                  {props.body ?? props.children}
                </ActionDialogShell.Description>
              </ActionDialogShell.Header>
            </ActionDialogShell.Body>
            <ActionDialogShell.Footer class={props.footerClass}>
              <Button
                type="button"
                variant="ghost"
                disabled={props.pending}
                loading={cancelPending()}
                onClick={() =>
                  props.onCancel ? props.onCancel() : props.onOpenChange(false)
                }
              >
                {props.cancelLabel ?? 'Cancel'}
              </Button>
              <Button
                type="button"
                variant={confirmVariant()}
                disabled={props.pending}
                loading={confirmPending()}
                onClick={props.onConfirm}
              >
                {props.confirmLabel ?? 'Confirm'}
              </Button>
            </ActionDialogShell.Footer>
          </ActionDialogShell>
        </Dialog>
      }
    >
      <ConfirmDrawer {...props} />
    </Show>
  );
}

/** Slide-out length; keep ≥ MobileDrawer's `duration-200` transition. */
const CLOSE_MS = 250;

/**
 * Opens the shared confirmation UI and resolves with the user's choice —
 * this dialog on desktop, a bottom drawer (`ConfirmDrawer`) on mobile.
 * With `save`, confirming keeps it open and pending until the save settles:
 * it closes once `save` resolves true, and stays open to try again or cancel
 * when it resolves false or rejects.
 */
export async function confirmDialog(
  props: PropsSource<ConfirmDialogDisplayProps>,
  options?: OpenDialogOptions & { save?: () => Promise<boolean> }
): Promise<boolean> {
  const { save, ...dialogOptions } = options ?? {};
  let confirmed = false;

  const handle = openDialog(
    (managedProps: ManagedDialogProps & ConfirmDialogDisplayProps) => {
      const [open, setOpen] = createSignal(true);
      const [saving, setSaving] = createSignal(false);
      let closeTimer: ReturnType<typeof setTimeout> | undefined;
      onCleanup(() => clearTimeout(closeTimer));

      const close = (choice: boolean) => {
        if (!open()) return;
        setOpen(false);
        const finalize = () => {
          confirmed = choice;
          managedProps.onOpenChange(false);
        };

        // The manager disposes immediately. Let the mobile drawer animate
        // closed before handing dismissal to it.
        if (isMobile()) closeTimer = setTimeout(finalize, CLOSE_MS);
        else finalize();
      };

      const confirm = async () => {
        if (!open() || saving()) return;
        if (!save) return close(true);
        const pressed = document.activeElement;
        setSaving(true);
        let saved = false;
        try {
          saved = await save();
        } finally {
          if (!saved) {
            setSaving(false);
            // The pending button dropped focus; give it back to try again.
            const lost =
              !document.activeElement ||
              document.activeElement === document.body;
            if (lost && pressed instanceof HTMLElement && pressed.isConnected)
              pressed.focus();
          }
        }
        if (saved) close(true);
      };

      return (
        <ConfirmDialog
          {...managedProps}
          open={managedProps.open && open()}
          pending={saving()}
          onOpenChange={(open) => !open && close(false)}
          onConfirm={() => fireAndForget(confirm(), 'confirm-dialog')}
        />
      );
    },
    props,
    dialogOptions
  );

  await handle.closed;
  return confirmed;
}
