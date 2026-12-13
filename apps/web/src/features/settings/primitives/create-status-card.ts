import { t } from '@app/lib/i18n';
import { startUiOperation } from '@app/observability/ui-operation';
import { thrownResultErrorHasCode } from '@core/util/result';
import { createMemo, createSignal } from 'solid-js';
import { v7 as uuidv7 } from 'uuid';
import {
  addStatus,
  canAddStatus,
  canChangeCategory,
  canDeleteStatus,
  categoryChangeBlock,
  changedStatusIds,
  deleteStatus,
  editStatus,
  hasStatusChanges,
  isStatusDraftValid,
  moveStatus,
  placeStatus,
  rebaseStatusDraft,
  type StatusCategory,
  type StatusDraft,
  statusChanges,
} from '../core/status-editor';
import type {
  StatusCatalogBinding,
  StatusTarget,
} from './status-catalog-adapter';

/**
 * One statuses card over its catalog: an unsaved draft laid over what is
 * saved, the card's actions, which rows changed, what may be deleted or
 * moved, and its traced save. A failed save keeps the draft.
 */
export function createStatusCard(options: {
  target: StatusTarget;
  catalog: StatusCatalogBinding;
  /** Recorded on the save's trace for a team card. */
  teamId?: string;
}) {
  const catalog = options.catalog;
  // The draft and the saved catalog it was begun over.
  const [edits, setEdits] = createSignal<{
    base: StatusDraft;
    draft: StatusDraft;
  }>();
  const [saving, setSaving] = createSignal(false);
  const [failure, setFailure] = createSignal<string>();

  const saved = () => catalog.saved() ?? [];
  // Rebased so a save never undoes what the catalog gained meanwhile.
  const draft = createMemo(() => {
    const current = edits();
    if (!current) return saved();
    return rebaseStatusDraft(current.base, current.draft, saved());
  });
  // A blank new row, or an edit put back by hand, is not a change.
  const dirty = createMemo(
    () => !!edits() && hasStatusChanges(saved(), draft())
  );
  const valid = createMemo(() => isStatusDraftValid(draft()));
  const canEdit = catalog.canEdit;
  const editable = () => canEdit() && !saving();
  const canSave = () => dirty() && valid() && editable();
  const changed = createMemo(() => changedStatusIds(saved(), draft()));

  const edit = (change: (draft: StatusDraft) => StatusDraft) => {
    if (!editable()) return;
    setFailure(undefined);
    setEdits({ base: saved(), draft: change(draft()) });
  };

  const actions = {
    add: (category: StatusCategory) => {
      if (!canAddStatus(draft())) return undefined;
      const id = uuidv7();
      edit((current) => addStatus(current, category, id));
      return id;
    },
    rename: (id: string, label: string) =>
      edit((current) => editStatus(current, id, { label })),
    color: (id: string, color: string | null) =>
      edit((current) => editStatus(current, id, { color })),
    remove: (id: string) => edit((current) => deleteStatus(current, id)),
    place: (id: string, category: StatusCategory, index: number) =>
      edit((current) => placeStatus(current, id, category, index)),
    /** Arrow keys move a row one place, into the next category where allowed. */
    move: (id: string, direction: -1 | 1) =>
      edit((current) => moveStatus(current, id, direction)),
  };

  /** Save this card alone, traced from the click to the next paint. */
  const save = async () => {
    if (!edits() || !canSave()) return;
    const current = draft();
    const before = saved();
    const changes = statusChanges(before, current);
    const operation = startUiOperation('settings.task_statuses.save', {
      attributes: {
        'status_catalog.target': options.target,
        'status_catalog.changed': changedStatusIds(before, current).size,
        'status_catalog.deleted': changes.archived.length,
        ...(options.teamId ? { 'team.id': options.teamId } : {}),
      },
    });
    setSaving(true);
    setFailure(undefined);
    try {
      await operation.run(() => catalog.save(changes));
      setEdits(undefined);
      operation.finish('success');
    } catch (error) {
      setFailure(
        thrownResultErrorHasCode(error, 'CONFLICT')
          ? t('settingsTasks.statusConflict')
          : t('settingsTasks.statusSaveFailed')
      );
      operation.finish('error');
    } finally {
      setSaving(false);
      operation.afterPaint();
    }
  };

  const cancel = () => {
    if (saving()) return;
    setFailure(undefined);
    setEdits(undefined);
  };

  return {
    target: options.target,
    saved,
    draft,
    dirty,
    valid,
    saving,
    canEdit,
    editable,
    canSave,
    changed,
    actions,
    save,
    cancel,
    canAdd: () => canAddStatus(draft()),
    deletable: (id: string) => canDeleteStatus(draft(), id),
    movesAcrossCategories: (id: string) => canChangeCategory(draft(), id),
    /** Why a status cannot change category, if it cannot. */
    categoryBlock: (id: string) => categoryChangeBlock(draft(), id),
    isNew: (id: string) =>
      draft().find((status) => status.id === id)?.isNew ?? false,
    /** A failed save's message, or why Save is unavailable. */
    error: () =>
      failure() ??
      (dirty() && !valid() ? t('settingsTasks.invalid') : undefined),
    /** Only a failed save's message, for the leave dialog. */
    saveError: failure,
  };
}

export type StatusCardState = ReturnType<typeof createStatusCard>;
