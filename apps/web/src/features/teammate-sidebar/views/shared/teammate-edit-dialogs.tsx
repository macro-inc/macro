import { MAX_AGENT_NAME_CHARS } from '@app/features/agent-creator/core/agent-draft';
import { MAX_PROFILE_CHARS } from '@app/features/agent-creator/core/character';
import { CloneBrainDropdownItem } from '@app/features/settings/components/clone-brain-item';
import type { CloneBrainAgent } from '@app/features/settings/primitives/clone-brain';
import { RemoveTeamAgentMenuItem } from '@app/features/settings/views/remove-team-agent';
import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import PencilLineIcon from '@icon/system/regular/pencil-line.svg';
import PencilSimpleIcon from '@icon/system/regular/pencil-simple.svg';
import WaveformIcon from '@icon/system/regular/waveform.svg';
import { ActionDialogShell, Button, Dialog, Dropdown, TextField } from '@ui';
import { createSignal, onCleanup, Show, untrack } from 'solid-js';

/**
 * The teammate's ⋯ menu in the sidebar head, for the team's owners and admins:
 * Rename, Change role, Change voice and Clone brain in the first group, and
 * destructive Remove agent in its own separated group.
 */
export function TeammateActionsMenu(props: {
  name: string;
  cloneBrain: CloneBrainAgent;
  onRename: () => void;
  onChangeRole: () => void;
  onChangeVoice: () => void;
  onRemove: () => void;
  triggerRef?: (element: HTMLButtonElement) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        ref={props.triggerRef}
        variant="ghost"
        size="icon-sm"
        aria-label={t('teammateSidebar.actionsFor', { name: props.name })}
        tooltip={t('teammateSidebar.actionsFor', { name: props.name })}
      >
        <DotsThreeIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content
        class="min-w-48 max-w-80"
        onCloseAutoFocus={props.onCloseAutoFocus}
      >
        <Dropdown.Group>
          <Dropdown.Item onSelect={props.onRename}>
            <PencilLineIcon class="size-4 shrink-0" />
            {t('common.rename')}
          </Dropdown.Item>
          <Dropdown.Item onSelect={props.onChangeRole}>
            <PencilSimpleIcon class="size-4 shrink-0" />
            {t('teammateSidebar.changeRole')}
          </Dropdown.Item>
          <Dropdown.Item onSelect={props.onChangeVoice}>
            <WaveformIcon class="size-4 shrink-0" />
            {t('teamAgents.changeVoice')}
          </Dropdown.Item>
          <CloneBrainDropdownItem agent={props.cloneBrain} />
        </Dropdown.Group>
        <Dropdown.Group>
          <RemoveTeamAgentMenuItem onSelect={props.onRemove} />
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

/**
 * Renames one agent teammate from the sidebar menu; stays open with the error
 * and draft intact when the save fails.
 */
export function RenameTeammateDialog(props: {
  open: boolean;
  name: string;
  onClose: () => void;
  onSave: (name: string) => Promise<void>;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  return (
    <Show when={props.open}>
      <RenameTeammateForm
        name={props.name}
        onClose={props.onClose}
        onSave={props.onSave}
        onCloseAutoFocus={props.onCloseAutoFocus}
      />
    </Show>
  );
}

function RenameTeammateForm(props: {
  name: string;
  onClose: () => void;
  onSave: (name: string) => Promise<void>;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  // Snapshot the name on open so an in-flight refetch does not clobber edits.
  const initial = untrack(() => props.name);
  const [value, setValue] = createSignal(initial);
  const [pending, setPending] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  const trimmed = () => value().trim();
  const tooLong = () => Array.from(trimmed()).length > MAX_AGENT_NAME_CHARS;
  const canSubmit = () =>
    !pending() &&
    trimmed().length > 0 &&
    !tooLong() &&
    trimmed() !== initial.trim();

  const submit = async (event: SubmitEvent) => {
    event.preventDefault();
    if (!canSubmit()) return;

    const next = trimmed();
    setPending(true);
    setFailed(false);
    try {
      await props.onSave(next);
      if (!disposed) props.onClose();
    } catch {
      if (!disposed) setFailed(true);
    } finally {
      if (!disposed) setPending(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !pending()) props.onClose();
      }}
      onCloseAutoFocus={props.onCloseAutoFocus}
      position="center"
      class="w-110"
      visibleScrim
    >
      <ActionDialogShell>
        <form
          class="flex min-h-0 flex-col"
          aria-busy={pending()}
          onSubmit={(event) =>
            fireAndForget(submit(event), 'teammate-sidebar.rename')
          }
        >
          <ActionDialogShell.Body>
            <ActionDialogShell.Header>
              <ActionDialogShell.Title>
                {t('teammateSidebar.renameTitle', { name: initial })}
              </ActionDialogShell.Title>
            </ActionDialogShell.Header>
            <TextField
              value={value()}
              onChange={(next) => {
                setValue(next);
                if (failed()) setFailed(false);
              }}
              validationState={failed() || tooLong() ? 'invalid' : 'valid'}
            >
              <TextField.Label>{t('teammateSidebar.rename')}</TextField.Label>
              {/* No native maxLength: HTML counts UTF-16 code units while the
                  server validates Unicode code points (Array.from). */}
              <TextField.Input
                placeholder={t('teammateSidebar.namePlaceholder')}
                readOnly={pending()}
                onFocus={(event) => event.currentTarget.select()}
              />
              <Show when={tooLong()}>
                <TextField.ErrorMessage>
                  {t('teammateSidebar.nameTooLong', {
                    max: MAX_AGENT_NAME_CHARS,
                  })}
                </TextField.ErrorMessage>
              </Show>
            </TextField>
            <Show when={failed()}>
              <p role="alert" class="text-sm text-failure">
                {t('teammateSidebar.renameFailed', { name: initial })}
              </p>
            </Show>
          </ActionDialogShell.Body>
          <ActionDialogShell.Footer>
            <Button
              type="button"
              variant="ghost"
              disabled={pending()}
              onClick={props.onClose}
            >
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="primary" disabled={!canSubmit()}>
              {pending()
                ? t('teammateSidebar.saving')
                : t('teammateSidebar.save')}
            </Button>
          </ActionDialogShell.Footer>
        </form>
      </ActionDialogShell>
    </Dialog>
  );
}

/**
 * Edits one agent teammate's role (job description) from the sidebar menu;
 * empty is valid (clears the role), and failures keep the dialog and draft open.
 */
export function ChangeTeammateRoleDialog(props: {
  open: boolean;
  name: string;
  role: string;
  onClose: () => void;
  onSave: (role: string) => Promise<void>;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  return (
    <Show when={props.open}>
      <ChangeTeammateRoleForm
        name={props.name}
        role={props.role}
        onClose={props.onClose}
        onSave={props.onSave}
        onCloseAutoFocus={props.onCloseAutoFocus}
      />
    </Show>
  );
}

function ChangeTeammateRoleForm(props: {
  name: string;
  role: string;
  onClose: () => void;
  onSave: (role: string) => Promise<void>;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const initialName = untrack(() => props.name);
  const initialRole = untrack(() => props.role);
  const [value, setValue] = createSignal(initialRole);
  const [pending, setPending] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  const trimmed = () => value().trim();
  const tooLong = () => Array.from(trimmed()).length > MAX_PROFILE_CHARS;
  const canSubmit = () =>
    !pending() && !tooLong() && trimmed() !== initialRole.trim();

  const submit = async (event: SubmitEvent) => {
    event.preventDefault();
    if (!canSubmit()) return;

    const next = trimmed();
    setPending(true);
    setFailed(false);
    try {
      await props.onSave(next);
      if (!disposed) props.onClose();
    } catch {
      if (!disposed) setFailed(true);
    } finally {
      if (!disposed) setPending(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !pending()) props.onClose();
      }}
      onCloseAutoFocus={props.onCloseAutoFocus}
      position="center"
      class="w-110"
      visibleScrim
    >
      <ActionDialogShell>
        <form
          class="flex min-h-0 flex-col"
          aria-busy={pending()}
          onSubmit={(event) =>
            fireAndForget(submit(event), 'teammate-sidebar.role')
          }
        >
          <ActionDialogShell.Body>
            <ActionDialogShell.Header>
              <ActionDialogShell.Title>
                {t('teammateSidebar.changeRoleTitle', { name: initialName })}
              </ActionDialogShell.Title>
            </ActionDialogShell.Header>
            <TextField
              value={value()}
              onChange={(next) => {
                setValue(next);
                if (failed()) setFailed(false);
              }}
              validationState={failed() || tooLong() ? 'invalid' : 'valid'}
            >
              <TextField.Label>{t('teammateSidebar.role')}</TextField.Label>
              {/* No native maxLength: HTML counts UTF-16 code units while the
                  server validates Unicode code points (Array.from). */}
              <TextField.TextArea
                placeholder={t('teammateSidebar.rolePlaceholder')}
                rows={4}
                readOnly={pending()}
                onKeyDown={(event) => {
                  if (event.isComposing) return;
                  if (
                    (event.metaKey || event.ctrlKey) &&
                    event.key === 'Enter'
                  ) {
                    event.preventDefault();
                    event.currentTarget.form?.requestSubmit();
                  }
                }}
              />
              <Show when={tooLong()}>
                <TextField.ErrorMessage>
                  {t('teammateSidebar.roleTooLong', {
                    max: MAX_PROFILE_CHARS,
                  })}
                </TextField.ErrorMessage>
              </Show>
            </TextField>
            <Show when={failed()}>
              <p role="alert" class="text-sm text-failure">
                {t('teammateSidebar.roleFailed')}
              </p>
            </Show>
          </ActionDialogShell.Body>
          <ActionDialogShell.Footer>
            <Button
              type="button"
              variant="ghost"
              disabled={pending()}
              onClick={props.onClose}
            >
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="primary" disabled={!canSubmit()}>
              {pending()
                ? t('teammateSidebar.saving')
                : t('teammateSidebar.save')}
            </Button>
          </ActionDialogShell.Footer>
        </form>
      </ActionDialogShell>
    </Dialog>
  );
}
