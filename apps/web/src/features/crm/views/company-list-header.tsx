import { useListLayout } from '@entity/composed/list-entity/shared';
import { cn } from '@ui/utils/classname';
import { createMemo, For, Show } from 'solid-js';
import { CrmSortHeader } from './list-sort-header';
import { useCrmDisplayOptions } from './use-crm';
import '../../next-soup/soup-view/views/tasks/list-property-value.css';
import {
  COMPANY_GRID_COLUMNS,
  companyGridTemplateAreas,
  companyGridTemplateColumns,
} from '../components/company-grid-template';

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
 * so the column labels line up with the property values in each row.
 * The Customer column sorts by name and the trailing Last Interaction
 * column by `updated_at`, which carries `crm_companies.last_interaction`.
 */
function CompanyListHeader(props: { class?: string }) {
  const displayOptions = useCrmDisplayOptions();

  // Mirror the row grid: hidden display-option columns collapse here too so
  // the header tracks stay aligned with CompanyGridLayout.
  const visibleColumns = createMemo(() =>
    COMPANY_GRID_COLUMNS.filter(
      (col) => displayOptions.options().listColumns[col.id]
    )
  );
  return (
    <div
      // px-3 (12px) matches each row's total horizontal inset — the row's
      // Entity.Root `mx-1` (4px) plus Entity.Layout `px-2` (8px) — so the
      // header grid tracks line up exactly with the row grid tracks.
      class={cn(
        'company-grid-row w-full grid items-center gap-2 px-3 h-10',
        'text-xs font-medium text-ink-extra-muted',
        'bg-surface',
        props.class
      )}
      style={{
        'grid-template-columns': companyGridTemplateColumns(
          visibleColumns(),
          false
        ),
        'grid-template-areas': companyGridTemplateAreas(
          visibleColumns(),
          false
        ),
      }}
    >
      <div style={{ 'grid-area': 'indicator' }} />
      <div style={{ 'grid-area': 'content' }} class="flex items-center min-w-0">
        <CrmSortHeader sortId="name" label="Customer" align="start" />
      </div>
      <For each={visibleColumns()}>
        {(col) => (
          <div
            style={{ 'grid-area': col.id }}
            class="flex items-center min-w-0 @min-[841px]/u-list:pl-2"
          >
            <span class="truncate @max-[840px]/u-list:hidden">{col.label}</span>
          </div>
        )}
      </For>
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
