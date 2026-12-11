import { t } from '@app/lib/i18n';
import XIcon from '@icon/system/regular/x.svg';
import type { AccountManagerScope } from '@service-storage/generated/schemas/accountManagerScope';
import { Button, Checkbox, Dialog, Panel } from '@ui';
import { createSignal, For, type JSX, Show } from 'solid-js';
import { ACCOUNT_MANAGER_SCOPES, scopeDescription, scopeLabel } from './scopes';

/**
 * One checkbox per scope a grant can hold. `disabled` shows a set that can't
 * be changed, such as a manager's view of what a person asked it to reach.
 */
export function ScopeChecklist(props: {
  selected: readonly AccountManagerScope[];
  onChange: (scopes: AccountManagerScope[]) => void;
  disabled?: boolean;
}) {
  const toggle = (scope: AccountManagerScope, checked: boolean) =>
    props.onChange(
      ACCOUNT_MANAGER_SCOPES.filter((each) =>
        each === scope ? checked : props.selected.includes(each)
      )
    );

  return (
    <fieldset class="flex flex-col gap-2.5">
      <legend class="sr-only">{t('accountManager.scopesLegend')}</legend>
      <For each={ACCOUNT_MANAGER_SCOPES}>
        {(scope) => (
          <Checkbox
            class="flex items-start gap-3"
            checked={props.selected.includes(scope)}
            disabled={props.disabled}
            onChange={(checked: boolean) => toggle(scope, checked)}
          >
            <Checkbox.Control class="mt-0.5" />
            <span class="flex min-w-0 flex-col">
              <Checkbox.Label class="text-sm text-ink">
                {scopeLabel(scope)}
              </Checkbox.Label>
              <Checkbox.Description class="text-xs text-ink-muted">
                {scopeDescription(scope)}
              </Checkbox.Description>
            </span>
          </Checkbox>
        )}
      </For>
    </fieldset>
  );
}

/**
 * A dialog that confirms an account manager's scopes: approving a request
 * (pre-checked with what it asked for) or editing an active grant. The
 * confirm button stays off until at least one scope is chosen. Mount it only
 * while open, so each opening starts from `initial`.
 */
export function ScopeDialog(props: {
  title: string;
  description: JSX.Element;
  /** Shown under the description, such as who the manager is. */
  details?: JSX.Element;
  initial: readonly AccountManagerScope[];
  confirmLabel: string;
  /** The scopes can only be read, not changed. */
  readOnly?: boolean;
  pending: boolean;
  failed?: boolean;
  onConfirm: (scopes: AccountManagerScope[]) => void;
  onClose: () => void;
}) {
  const [selected, setSelected] = createSignal<AccountManagerScope[]>([
    ...props.initial,
  ]);

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !props.pending && props.onClose()}
    >
      <Panel depth={2} class="rounded-xl text-ink">
        <Panel.Header class="gap-1 px-2">
          <Dialog.CloseButton
            as={Button}
            variant="ghost"
            size="icon-sm"
            disabled={props.pending}
          >
            <XIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
          </Dialog.CloseButton>
          <Dialog.Title as="span" class="m-0 p-0 text-sm font-medium">
            {props.title}
          </Dialog.Title>
        </Panel.Header>
        <Panel.Body class="flex flex-col gap-3 p-3">
          <p class="wrap-anywhere text-sm text-ink-muted">
            {props.description}
          </p>
          {props.details}
          <ScopeChecklist
            selected={selected()}
            onChange={setSelected}
            disabled={props.readOnly || props.pending}
          />
          <Show when={selected().length === 0}>
            <p class="text-xs text-alert-ink">
              {t('accountManager.scopesRequired')}
            </p>
          </Show>
          <Show when={props.failed}>
            <p role="alert" class="text-xs text-alert-ink">
              {t('accountManager.actionFailed')}
            </p>
          </Show>
          <div class="flex justify-end gap-1 pt-2">
            <Button
              variant="ghost"
              disabled={props.pending}
              onClick={() => props.onClose()}
            >
              {t('accountManager.cancel')}
            </Button>
            <Button
              variant="primary"
              disabled={props.pending || selected().length === 0}
              onClick={() => props.onConfirm(selected())}
            >
              {props.confirmLabel}
            </Button>
          </div>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
