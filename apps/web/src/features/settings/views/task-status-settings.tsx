import { t } from '@app/lib/i18n';
import { useBeforeLeave } from '@app/lib/split-router';
import { usePending } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode } from '@core/util/result';
import { SYSTEM_PROPERTY_IDS } from '@property';
import { usePropertyOptionsQuery } from '@queries/properties/options';
import { saveStatusCatalog } from '@queries/properties/status-options';
import type { PropertyOption } from '@service-properties/generated/schemas/propertyOption';
import type { TaskCompletionSettings } from '@service-properties/generated/schemas/taskCompletionSettings';
import { Button, Skeleton } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  Match,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import { v7 as uuidv7 } from 'uuid';
import {
  LiftedStatusRow,
  StatusCardFooter,
  StatusCategoryHeader,
  StatusDropSlot,
  StatusRow,
  StatusSectionLabel,
} from '../components/status-card';
import { StatusLeaveDialog } from '../components/status-leave-dialog';
import {
  addStatus,
  canAddStatus,
  canDeleteStatus,
  catalogOptions,
  categoryRows,
  changedStatusIds,
  deleteStatus,
  draftFromOptions,
  editStatus,
  hasStatusChanges,
  isStatusDraftValid,
  moveStatus,
  placeStatus,
  STATUS_CATEGORIES,
  type StatusDraft,
  statusChanges,
} from '../core/status-editor';
import { SettingsCard, SettingsRow, SettingsSection } from '../primitives';
import { createStatusDrag } from '../primitives/create-status-drag';

/** One catalog's saved statuses, its unsaved draft, and Save. */
function createStatusCard(options: {
  saved: Accessor<StatusDraft>;
  teamId: string | null;
  canEdit: boolean;
}) {
  const [edits, setEdits] = createSignal<StatusDraft>();
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal<string>();
  const draft = () => edits() ?? options.saved();
  const dirty = () => {
    const current = edits();
    return !!current && hasStatusChanges(options.saved(), current);
  };
  const edit = (change: (draft: StatusDraft) => StatusDraft) => {
    if (!options.canEdit || saving()) return;
    setError(undefined);
    setEdits(change(draft()));
  };
  const save = async () => {
    const current = edits();
    if (!current || saving()) return;
    if (!isStatusDraftValid(current)) {
      setError(t('settingsTasks.invalid'));
      return;
    }
    const changes = statusChanges(options.saved(), current);
    setSaving(true);
    setError(undefined);
    try {
      await saveStatusCatalog(
        { teamId: options.teamId },
        {
          ...changes,
          created: changes.created.map((status) => ({
            id: status.id,
            name: status.label,
            group: status.category,
            color: status.color,
          })),
        }
      );
      setEdits(undefined);
    } catch (failure) {
      setError(
        thrownResultErrorHasCode(failure, 'CONFLICT')
          ? t('settingsTasks.statusConflict')
          : t('settingsTasks.statusSaveFailed')
      );
    } finally {
      setSaving(false);
    }
  };
  return {
    canEdit: options.canEdit,
    saved: options.saved,
    draft,
    dirty,
    saving,
    error,
    edit,
    save,
    cancel: () => {
      setError(undefined);
      setEdits(undefined);
    },
  };
}

type StatusCardState = ReturnType<typeof createStatusCard>;

/** One statuses card: categories of rows, drag, and the footer. */
function StatusCard(props: { card: StatusCardState }) {
  const card = props.card;
  let container: HTMLDivElement | undefined;
  const isNew = (id: string) =>
    card.draft().find((status) => status.id === id)?.isNew ?? false;
  const drag = createStatusDrag({
    container: () => container,
    enabled: () => card.canEdit && !card.saving(),
    canChangeCategory: isNew,
    categoryOf: (id) =>
      card.draft().find((status) => status.id === id)?.category,
    onDrop: (id, target) =>
      card.edit((draft) =>
        placeStatus(draft, id, target.category, target.index)
      ),
  });
  // While dragging, the card shows where the row will land.
  const shown = createMemo(() => {
    const current = drag.drag();
    if (!current || current.target.refused) return card.draft();
    return placeStatus(
      card.draft(),
      current.id,
      current.target.category,
      current.target.index
    );
  });
  // Rows are keyed by id, so a rename field survives each keystroke.
  const byId = createMemo(
    () => new Map(shown().map((status) => [status.id, status]))
  );
  const changed = createMemo(() =>
    changedStatusIds(card.saved(), card.draft())
  );
  const lifted = () => {
    const current = drag.drag();
    return current && byId().get(current.id);
  };

  return (
    <div ref={container} class="flex flex-col gap-2">
      <For each={STATUS_CATEGORIES}>
        {(category) => (
          <div data-status-category={category} class="flex flex-col">
            <StatusCategoryHeader
              category={category}
              canEdit={card.canEdit}
              canAdd={canAddStatus(card.draft())}
              highlighted={drag.drag()?.target.category === category}
              onAdd={() =>
                card.edit((draft) => addStatus(draft, category, uuidv7()))
              }
            />
            <For each={categoryRows(shown(), category).map((row) => row.id)}>
              {(id) => (
                <Show
                  when={drag.drag()?.id !== id}
                  fallback={
                    <StatusDropSlot refused={!!drag.drag()?.target.refused} />
                  }
                >
                  <Show when={byId().get(id)}>
                    {(status) => (
                      <StatusRow
                        status={status()}
                        canEdit={card.canEdit}
                        isNew={status().isNew}
                        changed={changed().has(id)}
                        deletable={canDeleteStatus(card.draft(), id)}
                        handle={drag.handle(id)}
                        onMove={(direction) =>
                          card.edit((draft) => moveStatus(draft, id, direction))
                        }
                        onRename={(label) =>
                          card.edit((draft) => editStatus(draft, id, { label }))
                        }
                        onColor={(color) =>
                          card.edit((draft) => editStatus(draft, id, { color }))
                        }
                        onDelete={() =>
                          card.edit((draft) => deleteStatus(draft, id))
                        }
                      />
                    )}
                  </Show>
                </Show>
              )}
            </For>
          </div>
        )}
      </For>
      <Show when={card.dirty() || card.error()}>
        <StatusCardFooter
          pending={card.saving()}
          canSave={card.dirty() && !card.saving()}
          error={card.error()}
          onCancel={card.cancel}
          onSave={() => fireAndForget(card.save(), 'task-statuses-save')}
        />
      </Show>
      <Show when={drag.drag()}>
        {(current) => (
          <Show when={lifted()}>
            {(status) => <LiftedStatusRow drag={current()} status={status()} />}
          </Show>
        )}
      </Show>
    </div>
  );
}

const ownedBy = (
  options: readonly PropertyOption[],
  owner: { scope: 'user' } | { scope: 'team'; teamId: string }
) =>
  catalogOptions(options, (option) =>
    owner.scope === 'user'
      ? option.owner?.scope === 'user'
      : option.owner?.scope === 'team' && option.owner.team_id === owner.teamId
  );

/**
 * Settings > Tasks > Task statuses: the team's catalog first, then the
 * caller's own. Leaving with unsaved changes asks Keep editing, Discard or
 * Save.
 */
export function TaskStatusSettings(props: {
  team: TaskCompletionSettings | null | undefined;
}) {
  const options = usePropertyOptionsQuery(() => SYSTEM_PROPERTY_IDS.STATUS);
  usePending('settings.tasks.statuses', () => options.isPlaceholderData);
  // A new card when the team or the caller's role in it changes.
  const team = createMemo(() => {
    const teamId = props.team?.team_id;
    const canEdit = props.team?.can_edit ?? false;
    if (!teamId) return undefined;
    return untrack(() =>
      createStatusCard({
        saved: createMemo(() =>
          draftFromOptions(ownedBy(options.data, { scope: 'team', teamId }))
        ),
        teamId,
        canEdit,
      })
    );
  });
  const yours = createStatusCard({
    saved: createMemo(() =>
      draftFromOptions(ownedBy(options.data, { scope: 'user' }))
    ),
    teamId: null,
    canEdit: true,
  });
  const cards = () => [team(), yours].flatMap((card) => card ?? []);
  const dirty = () => cards().filter((card) => card.dirty());

  const [leaving, setLeaving] = createSignal<(allow: boolean) => void>();
  const [leaveSaving, setLeaveSaving] = createSignal(false);
  const finishLeave = (allow: boolean) => {
    leaving()?.(allow);
    setLeaving(undefined);
  };
  // A settings tab is a route param: switching tabs keeps Settings mounted.
  useBeforeLeave(
    ({ signal }) => {
      if (dirty().length === 0) return true;
      if (leaveSaving()) return false;
      finishLeave(false);
      return new Promise<boolean>((resolve) => {
        setLeaving(() => resolve);
        signal.addEventListener('abort', () => finishLeave(false), {
          once: true,
        });
      });
    },
    { params: true }
  );
  const saveAndLeave = async () => {
    setLeaveSaving(true);
    try {
      for (const card of dirty()) await card.save();
    } finally {
      setLeaveSaving(false);
    }
    if (dirty().length === 0) finishLeave(true);
  };

  return (
    <>
      <SettingsSection
        title={t('settingsTasks.statuses')}
        target="Task statuses"
      >
        <Switch>
          <Match when={options.isError && options.isPlaceholderData}>
            <SettingsCard>
              <SettingsRow label={t('settingsTasks.statusesLoadFailed')}>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() =>
                    fireAndForget(options.refetch(), 'task-statuses')
                  }
                >
                  {t('common.retry')}
                </Button>
              </SettingsRow>
            </SettingsCard>
          </Match>
          <Match when={options.isPlaceholderData}>
            <Skeleton.Row
              label={t('settingsTasks.statuses')}
              variant="entity"
            />
          </Match>
          <Match when={true}>
            <div class="flex flex-col gap-6">
              <Show when={team()}>
                {(card) => (
                  <div class="flex flex-col gap-2">
                    <StatusSectionLabel
                      label={props.team?.team_name ?? t('settingsTasks.team')}
                      locked={!card().canEdit}
                    />
                    <SettingsCard>
                      <StatusCard card={card()} />
                    </SettingsCard>
                  </div>
                )}
              </Show>
              <div class="flex flex-col gap-2">
                <Show when={team()}>
                  <StatusSectionLabel
                    label={t('settingsTasks.yours')}
                    locked={false}
                  />
                </Show>
                <SettingsCard>
                  <StatusCard card={yours} />
                </SettingsCard>
              </div>
            </div>
          </Match>
        </Switch>
      </SettingsSection>
      <StatusLeaveDialog
        open={!!leaving()}
        saving={leaveSaving()}
        error={dirty()
          .find((card) => card.error())
          ?.error()}
        onKeepEditing={() => finishLeave(false)}
        onDiscard={() => {
          for (const card of cards()) card.cancel();
          finishLeave(true);
        }}
        onSave={() => fireAndForget(saveAndLeave(), 'task-statuses-leave')}
      />
    </>
  );
}
