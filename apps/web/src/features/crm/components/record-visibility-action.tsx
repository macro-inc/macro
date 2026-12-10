import { t } from '@app/lib/i18n';
import ArchiveIcon from '@icon/system/regular/archive.svg';
import UndoIcon from '@icon/system/regular/arrow-u-up-left.svg';
import { Button, ConfirmDialog, cn } from '@ui';
import {
  createEffect,
  createSignal,
  createUniqueId,
  on,
  onCleanup,
  Show,
} from 'solid-js';

type RecordVisibilityActionProps = {
  recordId: string;
  kind: 'company' | 'contact';
  name: string;
  hidden: boolean;
  canManage: boolean;
  pending: boolean;
  parentArchived?: boolean;
  parentPending?: boolean;
  onOpenParent?: () => void;
  onChange: (
    hidden: boolean,
    onSuccess: () => void,
    onError: () => void
  ) => void;
};

/**
 * Archive uses the existing reversible, team-scoped hidden state. A visible
 * record offers Archive beside Add to pipeline; an archived one, Restore
 * beside its name. Each control shows in one state only, so it unmounts when
 * its record flips and its confirmation leaves with the old state instead of
 * closing over the new one: on phones that close can stall halfway.
 */
export function RecordVisibilityAction(props: RecordVisibilityActionProps) {
  return (
    <Show when={props.recordId} keyed>
      {(recordId) => <VisibilityControl {...props} recordId={recordId} />}
    </Show>
  );
}

/** The open section's control in `scope`: its tab, or on touch the picker. */
function focusOpenSection(scope: ParentNode) {
  const control = scope.querySelector<HTMLElement>(
    '[data-crm-record-sections] :is(:checked, [aria-haspopup])'
  );
  control?.focus({ preventScroll: true });
  return !!control && document.activeElement === control;
}

/** Whether nothing holds focus, as after a focused control disappears. */
const focusLost = () =>
  !document.activeElement || document.activeElement === document.body;

function VisibilityControl(props: RecordVisibilityActionProps) {
  const [confirming, setConfirming] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  const [submitting, setSubmitting] = createSignal(false);
  const permissionHintId = createUniqueId();
  const permissionHint = () => t('crmRecord.archivePermission');
  let alive = true;
  let button: HTMLButtonElement | undefined;
  // Read when the change starts: a pending button is disabled and drops focus.
  let returnFocus = false;
  let pressed: Element | null = null;
  let refocusWhenSettled = false;
  let sheet: HTMLElement | null | undefined;
  let pane: HTMLElement | null | undefined;
  onCleanup(() => {
    alive = false;
    if (!submitting() || !returnFocus) return;
    const id = props.recordId;
    requestAnimationFrame(() => {
      const open = sheet?.isConnected ? sheet : undefined;
      // Someone who moved on while the change saved keeps their focus. A sheet
      // focuses itself when its control goes, which isn't moving on.
      if (!focusLost() && document.activeElement !== open) return;
      // The same record can be open in another split.
      const scope = open ?? pane ?? document;
      const opposite = scope.querySelector<HTMLButtonElement>(
        `[data-crm-visibility-record="${CSS.escape(id)}"]`
      );
      opposite?.focus();
      if (opposite && document.activeElement === opposite) return;
      // A dialog that stays open would pull focus back into itself.
      if (open) {
        open.focus({ preventScroll: true });
        return;
      }
      // The opposite control isn't on screen; the record keeps focus instead.
      if (focusOpenSection(scope)) return;
      pane?.focus({ preventScroll: true });
    });
  });
  const label = () =>
    props.hidden ? t('crmRecord.restore') : t('crmRecord.archive');
  const title = () => {
    if (props.hidden && props.parentArchived)
      return t('crmRecord.restoreCompanyFirst');
    if (props.kind === 'company')
      return t(
        props.hidden
          ? 'crmRecord.restoreCompanyTitle'
          : 'crmRecord.archiveCompanyTitle'
      );
    return t(
      props.hidden
        ? 'crmRecord.restoreContactTitle'
        : 'crmRecord.archiveContactTitle'
    );
  };
  const body = () => {
    if (props.hidden && props.parentArchived)
      return t('crmRecord.restoreWithCompany');
    const name = props.name;
    if (props.kind === 'company')
      return t(
        props.hidden
          ? 'crmRecord.restoreCompanyBody'
          : 'crmRecord.archiveCompanyBody',
        { name }
      );
    return t(
      props.hidden
        ? 'crmRecord.restoreContactBody'
        : 'crmRecord.archiveContactBody',
      { name }
    );
  };
  const pending = () => props.pending || submitting();
  const submit = () => {
    if (!props.canManage || pending() || props.parentPending) return;
    if (props.hidden && props.parentArchived) return;
    setFailed(false);
    returnFocus = confirming() || document.activeElement === button;
    pressed = document.activeElement;
    sheet = button?.closest<HTMLElement>('[role="dialog"]');
    pane = button?.closest<HTMLElement>('[data-split-id]');
    setSubmitting(true);
    props.onChange(
      !props.hidden,
      () => {
        if (!alive) return;
        setSubmitting(false);
        setConfirming(false);
      },
      () => {
        if (!alive) return;
        // The mutation can still be pending, its button disabled, when this runs.
        refocusWhenSettled = returnFocus;
        setSubmitting(false);
        setFailed(true);
      }
    );
  };
  createEffect(
    on(
      pending,
      (isPending) => {
        if (isPending || !refocusWhenSettled) return;
        refocusWhenSettled = false;
        requestAnimationFrame(() => {
          if (!alive) return;
          // An open confirmation keeps its error; its pressed button retries.
          const target = confirming() ? pressed : button;
          if (!(target instanceof HTMLElement) || !target.isConnected) return;
          // A sheet focuses itself when its pressed button is disabled.
          const holder = target.closest('[role="dialog"]');
          if (!focusLost() && (!holder || document.activeElement !== holder))
            return;
          target.focus();
        });
      },
      { defer: true }
    )
  );
  const activate = () => {
    setFailed(false);
    if (props.hidden && props.kind === 'contact' && !props.parentArchived) {
      submit();
    } else {
      setConfirming(true);
    }
  };

  return (
    <>
      <Button
        ref={button}
        data-crm-visibility-record={props.recordId}
        variant="secondary"
        finish={props.hidden ? 'flat' : undefined}
        size="xs"
        class={cn(
          "focus-visible:ring-2 focus-visible:ring-accent/20 touch:min-h-6 touch:min-w-11 touch:my-2.5 touch:before:absolute touch:before:-inset-x-px touch:before:top-1/2 touch:before:h-11 touch:before:-translate-y-1/2 touch:before:content-['']",
          !props.hidden && 'shrink-0 gap-1'
        )}
        aria-describedby={!props.canManage ? permissionHintId : undefined}
        tooltip={props.canManage ? undefined : permissionHint()}
        disabled={!props.canManage || pending() || props.parentPending}
        loading={pending()}
        onClick={activate}
      >
        <Show
          when={props.hidden}
          fallback={<ArchiveIcon class="size-3 mobile:size-4" />}
        >
          <UndoIcon class="size-3" />
        </Show>
        {/* Phones keep the row for the record's name. */}
        <span class={props.hidden ? undefined : 'mobile:sr-only'}>
          {label()}
        </span>
      </Button>
      <Show when={!props.canManage}>
        <span id={permissionHintId} class="sr-only">
          {permissionHint()}
        </span>
      </Show>
      <Show when={failed() && !confirming()}>
        <span role="alert" class="text-xs text-failure">
          {t('crmRecord.restoreFailed')}
        </span>
      </Show>
      <ConfirmDialog
        open={confirming()}
        onOpenChange={(open) => {
          setConfirming(open);
          if (!open) setFailed(false);
        }}
        onCloseAutoFocus={(event) => {
          if (button?.isConnected) {
            event.preventDefault();
            button.focus();
          }
        }}
        title={title()}
        confirmLabel={
          props.hidden && props.parentArchived
            ? t('crmRecord.openCompany')
            : label()
        }
        pending={pending()}
        onConfirm={() => {
          if (!props.canManage || pending()) return;
          if (props.hidden && props.parentArchived) {
            setConfirming(false);
            props.onOpenParent?.();
          } else submit();
        }}
        body={
          <>
            {body()}
            <Show when={failed()}>
              <p role="alert" class="mt-3 text-failure">
                {t('crmRecord.visibilitySaveFailed')}
              </p>
            </Show>
          </>
        }
      />
    </>
  );
}
