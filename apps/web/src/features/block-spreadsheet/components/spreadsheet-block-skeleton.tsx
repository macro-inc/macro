import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import { SplitPanelContext } from '@components/app/split-layout/context';
import { isMobile } from '@core/mobile/isMobile';
import { Skeleton } from '@ui/components/Skeleton';
import { Show, useContext } from 'solid-js';
import { SpreadsheetSkeleton } from './SpreadsheetSkeleton';

/** The pane header's title and actions, in the slots the block fills. */
function HeaderSkeleton() {
  const panel = useContext(SplitPanelContext);
  return (
    <Show when={panel}>
      <SplitHeaderLeft>
        <Skeleton.Breadcrumb />
      </SplitHeaderLeft>
      <SplitHeaderRight>
        {/* Narrow headers collapse their labelled actions, as the real ones do. */}
        <span class="flex items-center gap-2 @max-[600px]/split-header:hidden">
          <Skeleton.Box radius="full" class="h-7 w-24" />
          <Skeleton.Box radius="full" class="h-7 w-24" />
          <Skeleton.Box radius="full" class="h-7 w-20" />
        </span>
      </SplitHeaderRight>
    </Show>
  );
}

/** The whole spreadsheet block while its code or document loads. */
export function SpreadsheetBlockSkeleton() {
  return (
    <SpreadsheetSkeleton
      frame="editor"
      ribbon={!isMobile()}
      header={<HeaderSkeleton />}
    />
  );
}
