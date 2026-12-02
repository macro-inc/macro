import { type Accessor, createEffect } from 'solid-js';
import type { CrmViewConfig } from '../core/saved-view';

export function createDefaultCrmView(input: {
  /** CRM access is still being proven, and it decides whether a default applies. */
  accessPending: Accessor<boolean>;
  personalLoading: Accessor<boolean>;
  teamLoading: Accessor<boolean>;
  personal: Accessor<CrmViewConfig | undefined>;
  team: Accessor<CrmViewConfig | undefined>;
  apply(config: CrmViewConfig): void;
}) {
  let applied = false;
  // Synchronize asynchronously loaded preferences into the live workspace once.
  createEffect(() => {
    if (
      applied ||
      input.accessPending() ||
      input.personalLoading() ||
      input.teamLoading()
    )
      return;
    applied = true;
    const config = input.personal() ?? input.team();
    if (config) input.apply(config);
  });
}
