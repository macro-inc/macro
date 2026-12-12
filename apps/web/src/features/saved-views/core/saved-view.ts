import { t } from '@app/lib/i18n';
import type { EntityAppearance } from '../../entity-appearance/core/appearance';
/** A saved definition grants access to its filters, never to matching items. */
export type SavedView = {
  id: string;
  ownerId: string;
  name: string;
  config: unknown;
  sharedTeamId: string | null;
  revision: number;
  appearance?: EntityAppearance | null;
};

export type SavedViewError = { code: string; message: string };
export type CreateSavedView = {
  id: string;
  name: string;
  config: unknown;
  sharedTeamId: string | null;
  appearance?: EntityAppearance | null;
};
export type UpdateSavedView = Omit<
  CreateSavedView,
  'sharedTeamId' | 'appearance'
> & {
  sharedTeamId?: string | null;
  expectedRevision: number;
};

/** A local definition has a stable identity before its first server write. */
export type NewSavedView = {
  id: string;
  kind: string;
  name: string;
  sharedTeamId: string | null;
  config: unknown;
  /** Copied at creation; later changes use the entity-appearance writer. */
  readonly appearance?: EntityAppearance | null;
};
export type SavedViewEntry =
  | { kind: 'saved'; record: SavedView }
  | { kind: 'draft'; draft: NewSavedView };

/** Keeps local creation at the end of the owning list without inventing a server record. */
export function appendSavedViewDraft(
  records: readonly SavedView[],
  draft?: NewSavedView
): SavedViewEntry[] {
  const entries: SavedViewEntry[] = records
    .filter((record) => record.id !== draft?.id)
    .map((record) => ({
      kind: 'saved',
      record,
    }));
  if (draft) entries.push({ kind: 'draft', draft });
  return entries;
}

/** A saved view's name is at most this long, on the server and in the dialog. */
export const SAVED_VIEW_NAME_MAX_LENGTH = 120;

/** "Name (copy)" in the interface language, cut so the suffix always fits. */
export function savedViewCopyName(name: string): string {
  const suffixLength = t('viewMenus.copyName', { name: '' }).length;
  return t('viewMenus.copyName', {
    name: name.slice(0, SAVED_VIEW_NAME_MAX_LENGTH - suffixLength),
  });
}
