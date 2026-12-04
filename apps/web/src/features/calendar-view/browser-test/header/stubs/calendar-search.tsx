import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { SearchBar } from '../../../../../components/view-shell';

export * from '../../../../../features/calendar-view/components/CalendarSearch';

/** The search control's resting faces: its icon when compact, which expands
 * it, else the field. */
export function CalendarSearch(props: {
  expanded?: boolean;
  onExpand?: () => void;
}) {
  return (
    <div class="relative h-[var(--view-search-height,2.5rem)] w-full min-w-0 flex-1">
      <Show
        when={props.expanded === false}
        fallback={
          <SearchBar
            label="Search events"
            placeholder="Search"
            value=""
            onValueChange={() => {}}
          />
        }
      >
        <Button
          aria-label="Search events"
          variant="secondary"
          size="icon-md"
          onClick={() => props.onExpand?.()}
        >
          <SearchIcon class="size-4" />
        </Button>
      </Show>
    </div>
  );
}
