import { type Accessor, createEffect } from 'solid-js';
import type { CrmContext } from '../context/crm-context';
import type { CrmViewConfig } from '../core/saved-view';

export function createDefaultCrmView(input: {
  /**
   * Decides whether a default applies: without CRM access Customers shows the
   * member's pipelines, which a default view would leave.
   */
  access: CrmContext['accessState'];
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
      input.access() === 'pending' ||
      input.personalLoading() ||
      input.teamLoading()
    )
      return;
    applied = true;
    if (input.access() === 'denied') return;
    const config = input.personal() ?? input.team();
    if (config) input.apply(config);
  });
}
