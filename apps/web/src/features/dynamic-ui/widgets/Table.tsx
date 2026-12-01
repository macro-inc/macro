import { createElementSize } from '@solid-primitives/resize-observer';
import { cn } from '@ui';
import { createSignal, For, Index, Show } from 'solid-js';
import { readableDate } from '../core/dates';
import { formatValue } from '../core/format';
import type { NumberFormat, TableColumn, WidgetOf } from '../view';
import { WidgetFrame } from './WidgetFrame';

/** Text this short never wraps in its cell. */
const SHORT_TEXT = 24;

/** A cell as it reads: numbers by the column's format, ISO days as dates. */
function cellText(
  cell: string | number | null | undefined,
  format: NumberFormat | undefined
): string {
  return typeof cell === 'string'
    ? readableDate(cell)
    : formatValue(cell, format);
}

export type TableProps = Omit<WidgetOf<'table'>, 'type'>;

/** Numbers read best lined up on their right edge, text on its left. */
function alignment(
  column: TableColumn,
  cells: readonly (string | number | null | undefined)[]
): 'start' | 'end' {
  if (column.align) return column.align;
  if (column.format) return 'end';
  const filled = cells.filter((cell) => cell !== null && cell !== undefined);
  return filled.length > 0 && filled.every((cell) => typeof cell === 'number')
    ? 'end'
    : 'start';
}

/**
 * Rows of values under labelled columns. A wide table scrolls sideways
 * inside its card, never the page; the first column stays put while it
 * does, so each row keeps its name.
 */
export function Table(props: TableProps) {
  const aligns = () =>
    props.columns.map((column, index) =>
      alignment(
        column,
        props.rows.map((row) => row[index])
      )
    );
  // Short text stays on one line, so a column is as wide as its words;
  // long text wraps in a column wide enough to read.
  const short = () =>
    props.columns.map((column, index) =>
      [
        column.label,
        ...props.rows.map((row) => cellText(row[index], column.format)),
      ].every((text) => text.length <= SHORT_TEXT)
    );
  const [scroller, setScroller] = createSignal<HTMLElement>();
  const size = createElementSize(scroller);
  const [scrolled, setScrolled] = createSignal(0);
  // More columns past the right edge: the edge fades, so the table reads as
  // one that scrolls.
  const more = () => {
    const element = scroller();
    if (!element || !size.width) return false;
    return scrolled() + element.clientWidth < element.scrollWidth - 1;
  };
  return (
    <WidgetFrame kind="table" title={props.title} summary={props.summary} flush>
      <div
        ref={setScroller}
        onScroll={(event) => setScrolled(event.currentTarget.scrollLeft)}
        class={cn(
          'max-w-full overflow-x-auto overscroll-x-contain [scrollbar-width:thin]',
          more() &&
            '[mask-image:linear-gradient(to_right,#000_calc(100%-48px),transparent)]'
        )}
        role="region"
        aria-label={props.title || props.summary || undefined}
        // A scrolling region takes focus so a keyboard can scroll it.
        tabIndex={0}
      >
        <table class="w-full border-separate border-spacing-0 text-sm">
          <Show when={props.summary && !props.title}>
            <caption class="sr-only">{props.summary}</caption>
          </Show>
          <thead>
            <tr>
              <For each={props.columns}>
                {(column, index) => (
                  <th
                    scope="col"
                    class={cn(
                      'border-b border-edge-muted px-3 pb-2 text-xs font-medium whitespace-nowrap text-ink-muted first:pl-4 last:pr-4',
                      aligns()[index()] === 'end' ? 'text-right' : 'text-left',
                      index() === 0 && 'sticky left-0 z-[1] bg-surface',
                      index() === 0 &&
                        scrolled() > 0 &&
                        'shadow-[1px_0_0_var(--color-edge-muted)]'
                    )}
                  >
                    {column.label}
                  </th>
                )}
              </For>
            </tr>
          </thead>
          <tbody>
            <For each={props.rows}>
              {(row) => (
                <tr class="group/row">
                  <Index each={props.columns}>
                    {(column, index) => (
                      <td
                        class={cn(
                          'border-b border-edge-muted/60 px-3 py-2 align-top text-ink group-last/row:border-b-0 first:pl-4 last:pr-4',
                          aligns()[index] === 'end'
                            ? 'text-right tabular-nums whitespace-nowrap'
                            : 'text-left',
                          short()[index]
                            ? 'whitespace-nowrap'
                            : 'min-w-48 wrap-break-word',
                          index === 0 &&
                            'sticky left-0 z-[1] bg-surface font-medium',
                          index === 0 &&
                            scrolled() > 0 &&
                            'shadow-[1px_0_0_var(--color-edge-muted)]',
                          (row[index] === null || row[index] === undefined) &&
                            'text-ink-extra-muted'
                        )}
                      >
                        {cellText(row[index], column().format)}
                      </td>
                    )}
                  </Index>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
      <Show when={props.caption}>
        <p class="border-t border-edge-muted px-4 py-2.5 text-xs text-ink-muted">
          {props.caption}
        </p>
      </Show>
    </WidgetFrame>
  );
}
