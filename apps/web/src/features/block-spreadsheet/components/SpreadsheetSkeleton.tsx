import { OfficeRibbonSkeleton } from '@core/component/OfficeRibbon/skeleton';
import { createRibbonTabsOnlyStore } from '@core/component/OfficeRibbon/tabs-only';
import { Skeleton } from '@ui/components/Skeleton';
import { For, type JSX, Show } from 'solid-js';

export const SPREADSHEET_TABS_ONLY_STORE = createRibbonTabsOnlyStore(
  'spreadsheet-ribbon-tabs-only-v1'
);

// Matches SpreadsheetGrid at 100% zoom so the grid replaces this in place.
// Kept free of engine and document imports so loading states elsewhere can
// show it before the spreadsheet chunk arrives.
const DEFAULT_COLUMN_WIDTH = 100;
const ROW_HEIGHT = 21;
const COLUMN_HEADER_HEIGHT = 24;
const ROW_HEADER_WIDTH = 46;
// A cell's width inside its horizontal padding.
const CELL_TEXT_WIDTH = DEFAULT_COLUMN_WIDTH - 12;
const ROWS = Array.from({ length: 60 }, (_, index) => index);
const COLUMNS = Array.from({ length: 24 }, (_, index) => index);

/** The placeholder shape of a typical sheet: a title, a header row, labels in
 * the first column and right-aligned figures, with a few blank rows. */
function placeholder(row: number, column: number) {
  if (row === 0) return column === 0 ? { width: 70, start: true } : undefined;
  if (row === 1 || row > 22 || column > 6 || row % 7 === 0) return;
  const seed = (row * 37 + column * 101) % 11;
  if (row === 2) return { width: 45 + seed * 3, start: column === 0 };
  if (column === 0) return { width: 40 + seed * 4, start: true };
  return seed < 2 ? undefined : { width: 28 + seed * 3, start: false };
}

/**
 * What the skeleton stands in for: the grid alone (inside the editor, under
 * its real toolbar) or the editor (toolbar, formula bar, grid).
 */
export type SpreadsheetSkeletonFrame = 'grid' | 'editor';

/** The ribbon and the formula bar, at their real heights. */
function EditorBarsSkeleton(props: { ribbon: boolean }) {
  return (
    <>
      <Show when={props.ribbon}>
        <OfficeRibbonSkeleton
          tabs={4}
          tabsOnlyStore={SPREADSHEET_TABS_ONLY_STORE}
        />
      </Show>
      <div class="flex h-7 shrink-0 items-center border-b border-edge-muted touch:h-[44px]">
        <div class="flex h-full w-24 shrink-0 items-center border-r border-edge-muted px-3 touch:w-18 touch:px-2">
          <Skeleton.Line size="xs" width={16} />
        </div>
      </div>
    </>
  );
}

/** The grid before the sheet opens, its headers and figures in place. */
export function SpreadsheetSkeleton(props: {
  label?: string;
  frame?: SpreadsheetSkeletonFrame;
  /**
   * With the editor frame, the ribbon's placeholder: a phone has none (its
   * commands are in a bar at the bottom), so its entry decides.
   */
  ribbon?: boolean;
  /** Shapes portaled elsewhere, such as the pane header's. */
  header?: JSX.Element;
}) {
  const frame = () => props.frame ?? 'grid';
  return (
    <Skeleton.Root
      label={props.label ?? 'Opening spreadsheet'}
      class="flex h-full min-h-64 min-w-0 flex-1 flex-col overflow-hidden bg-panel"
    >
      {props.header}
      <Show when={frame() === 'editor'}>
        <EditorBarsSkeleton ribbon={!!props.ribbon} />
      </Show>
      {/* The grid is wider and taller than any pane; it never sizes the pane. */}
      <div class="relative min-h-0 flex-1">
        <div class="absolute inset-0 flex flex-col overflow-hidden">
          <div
            class="flex shrink-0 bg-panel text-ink-muted select-none"
            style={{ height: `${COLUMN_HEADER_HEIGHT}px` }}
            aria-hidden="true"
          >
            <div
              class="shrink-0 border-b border-r border-ink/12"
              style={{ width: `${ROW_HEADER_WIDTH}px` }}
            />
            <For each={COLUMNS}>
              {(column) => (
                <div
                  class="flex shrink-0 items-center justify-center border-b border-r border-ink/12 text-[11px] font-medium opacity-60"
                  style={{ width: `${DEFAULT_COLUMN_WIDTH}px` }}
                >
                  {String.fromCharCode(65 + column)}
                </div>
              )}
            </For>
          </div>
          <div class="min-h-0 flex-1" aria-hidden="true">
            <For each={ROWS}>
              {(row) => (
                <div class="flex" style={{ height: `${ROW_HEIGHT}px` }}>
                  <div
                    class="flex shrink-0 items-center justify-center border-b border-r border-ink/12 bg-panel text-[11px] text-ink-muted opacity-60 select-none"
                    style={{ width: `${ROW_HEADER_WIDTH}px` }}
                  >
                    {row + 1}
                  </div>
                  <For each={COLUMNS}>
                    {(column) => {
                      const bar = placeholder(row, column);
                      return (
                        <div
                          class="flex shrink-0 items-center border-b border-r border-ink/12 px-1.5"
                          classList={{ 'justify-end': bar && !bar.start }}
                          style={{ width: `${DEFAULT_COLUMN_WIDTH}px` }}
                        >
                          {bar && (
                            <Skeleton.Line
                              size={row === 0 ? 'sm' : 'xs'}
                              width={Math.round(
                                (bar.width * CELL_TEXT_WIDTH) / 100
                              )}
                            />
                          )}
                        </div>
                      );
                    }}
                  </For>
                </div>
              )}
            </For>
          </div>
        </div>
      </div>
    </Skeleton.Root>
  );
}
