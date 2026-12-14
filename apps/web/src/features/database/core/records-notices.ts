import type { DatabaseRowMutation } from './table';
import {
  type DatabaseWriteFailure,
  databaseWriteMessage,
} from './write-failure';

/** A saved record outside the currently loaded rows. */
export type HiddenSavedRecord = {
  rowId: string;
  created: boolean;
  /** The record was created, but the view has no column to type its first value in. */
  noEditableColumns?: boolean;
  /** More pages remain, so absence does not prove a filter exclusion. */
  unloaded?: boolean;
};

/** The notice for a change that did not save; `uncertain` when a new row may be saved already. */
export function saveFailureNotice(
  failure: DatabaseWriteFailure,
  label: string
): { uncertain: boolean; title: string; message: string; actionLabel: string } {
  if (failure.kind === 'outcome-unknown')
    return {
      uncertain: true,
      title: 'This row may already be saved.',
      message:
        'Check the latest rows against your draft, then discard the draft. Refreshing will not submit it again.',
      actionLabel: 'Refresh',
    };
  return {
    uncertain: false,
    title: `Could not save ${label}.`,
    message: databaseWriteMessage(failure),
    actionLabel: 'Retry',
  };
}

/** The notice for a new record whose first values did not save. */
export function draftFailureNotice(
  uncertain: boolean,
  error: string | undefined
): { message: string; actionLabel: string } {
  return uncertain
    ? {
        message:
          'This row may already be saved. Check the latest rows, then discard this draft.',
        actionLabel: 'Refresh',
      }
    : { message: error ?? '', actionLabel: 'Retry' };
}

/**
 * The notice for a saved record the view no longer shows. Without a
 * `message`, the record is outside the view's filters, and the notice names it.
 */
export function hiddenRecordNotice(saved: HiddenSavedRecord | undefined): {
  title: string;
  message?: string;
} {
  const title = hiddenRecordTitle(saved);
  if (saved?.noEditableColumns)
    return {
      title,
      message:
        'This view has no editable columns. Open the record to see its details.',
    };
  if (saved?.unloaded)
    return { title, message: 'Open the record to view or edit it.' };
  return { title };
}

function hiddenRecordTitle(saved: HiddenSavedRecord | undefined) {
  if (saved?.created)
    return saved.noEditableColumns || saved.unloaded
      ? 'Record created'
      : 'Record created outside this view';
  return saved?.unloaded ? 'Record saved' : 'Record saved outside this view';
}

/** A failed change to this record, not to another row the record panel does not show. */
export function recordSaveError(
  failed: { mutation: DatabaseRowMutation; label: string } | undefined,
  rowId: string
): string | undefined {
  return failed?.mutation.kind === 'cell' && failed.mutation.rowId === rowId
    ? `Your change to ${failed.label} was not saved.`
    : undefined;
}

/** Why the record panel shows a record the filtered view does not. */
export function outsideViewReason(canEdit: boolean): string {
  return `This record doesn’t match your filters. You can ${canEdit ? 'keep editing' : 'view'} it here.`;
}
