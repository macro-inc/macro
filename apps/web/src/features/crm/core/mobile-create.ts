import type { CrmActivityTab } from './navigation';
import type { PipelineRecordType } from './pipeline';

export type CrmAccessState = 'pending' | 'allowed' | 'denied' | 'error';

export type CrmWorkspaceMobileCreate =
  | 'company'
  | 'contact'
  | 'suppress'
  | 'none';

/**
 * What the CRM workspace list pane contributes to the phone floating create
 * slot (`region="accessory"`).
 *
 * - `'company'` / `'contact'`: render the matching floating pill.
 * - `'suppress'`: claim the slot empty so the app-wide `+ Company` fallback
 *   does not bleed through while access is pending/errored, while a child view
 *   (Sales activity or a generic pipeline) owns its own pill, while a
 *   pipeline is loading/unavailable, or while the list has a selection (its
 *   toolbar sits where the pill would).
 * - `'none'`: do not override the app-wide slot (denied members on a shared
 *   pipeline keep the app-wide `+ New` fallback).
 */
export function crmWorkspaceMobileCreate(state: {
  accessState: CrmAccessState;
  peopleActive: boolean;
  activityTab: CrmActivityTab | undefined;
  pipelineId: string | undefined;
  pipelineRecordType: PipelineRecordType | null | undefined;
  selecting: boolean;
}): CrmWorkspaceMobileCreate {
  if (state.accessState === 'denied') return 'none';
  if (state.accessState !== 'allowed') return 'suppress';
  if (state.activityTab || state.selecting) return 'suppress';
  if (state.pipelineId) {
    if (state.pipelineRecordType === 'company') return 'company';
    if (state.pipelineRecordType === 'contact') return 'contact';
    return 'suppress';
  }
  if (state.peopleActive) return 'contact';
  return 'company';
}

export type GenericPipelineAddEntryMode =
  | 'toolbar'
  | 'floating'
  | 'suppress'
  | 'none';

/**
 * Where a generic pipeline puts its `Add entry` action:
 * - Desktop keeps it in the toolbar (when editable).
 * - Touch with allowed CRM access moves it to the floating `+ Entry` pill (or
 *   suppresses the app-wide `+ Company` fallback when read-only).
 * - Touch while CRM access is pending or errored suppresses the floating slot
 *   to match the workspace suppressor until access resolves.
 * - Touch with denied CRM access (a denied member on a shared generic pipeline)
 *   leaves the app-wide `+ New` pill alone and keeps `Add entry` in the
 *   toolbar when editable.
 */
export function genericPipelineAddEntryMode(state: {
  touch: boolean;
  accessState: CrmAccessState;
  canEdit: boolean;
}): GenericPipelineAddEntryMode {
  if (!state.touch || state.accessState === 'denied') {
    return state.canEdit ? 'toolbar' : 'none';
  }
  if (state.accessState !== 'allowed') return 'suppress';
  return state.canEdit ? 'floating' : 'suppress';
}
