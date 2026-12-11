import { t } from '@app/lib/i18n';
import { OfficeRibbonSkeleton } from '@core/component/OfficeRibbon/skeleton';
import { createRibbonTabsOnlyStore } from '@core/component/OfficeRibbon/tabs-only';
import { Skeleton } from '@ui';
import { Show } from 'solid-js';

export const DOCX_TABS_ONLY_STORE = createRibbonTabsOnlyStore(
  'docx-ribbon-tabs-only-v1'
);

/**
 * A Word document before it opens: the ribbon placeholder (omitted on a phone,
 * where a bar at the bottom stands in for it) over a page sheet in the reading
 * column.
 */
export function DocxSkeleton(props: { ribbon?: boolean }) {
  return (
    <div class="flex size-full min-h-0 flex-col">
      <Show when={props.ribbon ?? true}>
        <OfficeRibbonSkeleton tabs={3} tabsOnlyStore={DOCX_TABS_ONLY_STORE} />
      </Show>
      <div class="min-h-0 flex-1">
        <Skeleton.DocPage
          label={t('documentLoading.document')}
          variant="paged"
        />
      </div>
    </div>
  );
}
