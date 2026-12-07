import { Skeleton } from '@ui/components/Skeleton';
import { For, Show } from 'solid-js';
import { RIBBON_ROW_HEIGHT, RIBBON_TAB_ROW_HEIGHT } from './metrics';
import { type RibbonEditor, useRibbonTabsOnlyStorage } from './tabs-only';

/**
 * The office ribbon before its editor loads, at the ribbon's height (tab row,
 * command row and bottom border), so the document doesn't move when it
 * arrives. Kept free of the ribbon's own imports so loading states can show
 * it before the editor's chunk arrives. Someone who chose Show tabs only gets
 * the tab row alone, as the ribbon will open.
 */
export function RibbonSkeleton(props: { tabs: number; editor: RibbonEditor }) {
  const tabsOnly =
    useRibbonTabsOnlyStorage(props.editor)?.restore(false) ?? false;
  return (
    <div
      class="flex shrink-0 flex-col border-edge-muted border-b px-2"
      classList={{ 'pb-1': !tabsOnly }}
      style={{
        height: `${RIBBON_TAB_ROW_HEIGHT + (tabsOnly ? 0 : RIBBON_ROW_HEIGHT) + 1}px`,
      }}
    >
      <div
        class="flex items-center gap-5 px-2"
        style={{ height: `${RIBBON_TAB_ROW_HEIGHT}px` }}
      >
        <For each={[36, 40, 44, 52, 58, 64].slice(0, props.tabs)}>
          {(width) => <Skeleton.Line size="xs" width={width} />}
        </For>
      </div>
      <Show when={!tabsOnly}>
        <Skeleton.Box radius="md" class="w-full flex-1" />
      </Show>
    </div>
  );
}
