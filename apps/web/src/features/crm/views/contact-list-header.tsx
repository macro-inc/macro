import { t } from '@app/lib/i18n';
import { useListLayout } from '@entity/composed/list-entity/shared';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';
import { contactGridTemplate } from '../components/contact-grid-template';
import { CrmSortHeader } from './list-sort-header';

/**
 * Sticky People header aligned with the contact row tracks. Must be used
 * inside a ListLayoutProvider; only the wide layout has columns.
 */
export function ResponsiveContactListHeader(props: { class?: string }) {
  const layout = useListLayout();
  return (
    <Show when={layout?.isWide() ?? true}>
      <div
        // px-3 matches the row's Entity.Root `mx-1` plus Entity.Layout `px-2`.
        class={cn(
          'w-full grid items-center gap-2 px-3 h-10 text-xs font-medium text-ink-extra-muted bg-surface',
          props.class
        )}
        style={contactGridTemplate(false)}
      >
        <div style={{ 'grid-area': 'indicator' }} />
        <div
          style={{ 'grid-area': 'content' }}
          class="flex items-center min-w-0"
        >
          <CrmSortHeader sortId="name" label="Person" align="start" />
        </div>
        <div style={{ 'grid-area': 'role' }} class="truncate">
          {t('crm.role')}
        </div>
        <div style={{ 'grid-area': 'company' }} class="truncate">
          Company
        </div>
        <div style={{ 'grid-area': 'timestamp' }} class="flex min-w-0">
          <CrmSortHeader
            sortId="updated_at"
            label="Last contacted"
            align="end"
            title="Most recent email interaction, incoming or outgoing"
          />
        </div>
      </div>
    </Show>
  );
}
