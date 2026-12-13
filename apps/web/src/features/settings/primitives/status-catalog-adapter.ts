import type { Accessor } from 'solid-js';
import type { StatusChanges, StatusDraft } from '../core/status-editor';

export type StatusTarget = 'personal' | 'team';

/**
 * One catalog as the status settings page sees it. The page reads and saves
 * catalogs only through this shape, so the data layer under it can change
 * without touching the cards, drafts, dialogs or phone views.
 */
export type StatusCatalogBinding = {
  loading: Accessor<boolean>;
  failed: Accessor<boolean>;
  retry: () => Promise<unknown>;
  /** The saved catalog as a draft, once loaded. */
  saved: Accessor<StatusDraft | undefined>;
  canEdit: Accessor<boolean>;
  /** Save this catalog's changes; rejects with the server's error. */
  save: (changes: StatusChanges) => Promise<void>;
};

export type StatusCatalogAdapter = {
  /** The caller's team, or undefined without one. */
  team: Accessor<{ id: string; name: string } | undefined>;
  catalog: (target: StatusTarget) => StatusCatalogBinding;
};
