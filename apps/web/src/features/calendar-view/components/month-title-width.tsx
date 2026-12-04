import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { Button } from '@ui';
import { For } from 'solid-js';

/**
 * An invisible copy of the month title button as wide as its widest label.
 * Stacked in one grid cell with the shown title, it keeps the title's width,
 * and so where the header wraps, the same whichever month is shown. The
 * labels are drawn from an attribute so they add no text to the page.
 */
export function MonthTitleWidth(props: { labels: readonly string[] }) {
  return (
    <span
      aria-hidden="true"
      class="invisible col-start-1 row-start-1 flex min-w-0"
      data-month-title-width=""
    >
      <Button as="span" variant="ghost" size="md" tabIndex={-1}>
        <span class="grid text-xl font-semibold tabular-nums">
          <For each={props.labels}>
            {(label) => (
              <span
                data-label={label}
                class="col-start-1 row-start-1 whitespace-nowrap before:content-[attr(data-label)]"
              />
            )}
          </For>
        </span>
        <CaretDownIcon class="size-3 shrink-0" />
      </Button>
    </span>
  );
}

/** The twelve month titles of `year`, in the given title format. */
export function monthTitlesOfYear(
  year: number,
  format: (date: Date) => string
): string[] {
  return Array.from({ length: 12 }, (_, month) =>
    format(new Date(year, month, 1))
  );
}
