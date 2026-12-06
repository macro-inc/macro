import { useListLayout } from '@entity/composed/list-entity/shared';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';
import { companyGridTemplate } from '../components/company-grid-template';
import { CrmSortHeader } from './list-sort-header';

/**
 * Responsive wrapper that only shows the header when layout is wide.
 * Must be used inside a ListLayoutProvider.
 */
export function ResponsiveCompanyListHeader(props: { class?: string }) {
  const layout = useListLayout();
  const isWide = () => layout?.isWide() ?? true;

  return (
    <Show when={isWide()}>
      <CompanyListHeader class={props.class} />
    </Show>
  );
}

/**
 * Sticky table header mirroring the column template of CompanyGridLayout
 * so the column labels line up with each row. The Customer column sorts by
 * name and the trailing Last Interaction column by `updated_at`, which
 * carries `crm_companies.last_interaction`.
 */
function CompanyListHeader(props: { class?: string }) {
  return (
    <div
      // px-3 (12px) matches each row's total horizontal inset — the row's
      // Entity.Root `mx-1` (4px) plus Entity.Layout `px-2` (8px) — so the
      // header grid tracks line up exactly with the row grid tracks.
      class={cn(
        'w-full grid items-center gap-2 px-3 h-10',
        'text-xs font-medium text-ink-extra-muted',
        'bg-surface',
        props.class
      )}
      style={companyGridTemplate(false)}
    >
      <div style={{ 'grid-area': 'indicator' }} />
      <div style={{ 'grid-area': 'content' }} class="flex items-center min-w-0">
        <CrmSortHeader sortId="name" label="Customer" align="start" />
      </div>
      <div
        style={{ 'grid-area': 'timestamp' }}
        class="flex items-center min-w-0"
      >
        <CrmSortHeader
          sortId="updated_at"
          label="Last Interaction"
          align="end"
        />
      </div>
    </div>
  );
}
