import { t } from '@app/lib/i18n';
import { RibbonSkeleton } from '@core/component/OfficeRibbon/skeleton';
import { isMobile } from '@core/mobile/isMobile';
import { Skeleton } from '@ui';
import { Show } from 'solid-js';

/**
 * A Word document before it opens: the ribbon (on a phone, a bar at the
 * bottom stands in for it) over a page sheet in the reading column.
 */
export function DocxSkeleton() {
  return (
    <div class="flex size-full min-h-0 flex-col">
      <Show when={!isMobile()}>
        <RibbonSkeleton tabs={3} editor="docx" />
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
