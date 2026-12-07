import CheckCircleFillIcon from '@icon/system/fill/check-circle-fill.svg';
import { Show } from 'solid-js';
import type { FeedEntry } from '../core/lists';
import { SuggestionTile } from './suggestion-tile';

/**
 * The start of a row: its tile in its own colour, which tells one row from
 * the next. A finished row shows a check, and a dismissed one a grey tile.
 */
export function RowTile(props: { entry: FeedEntry }) {
  const settled = () =>
    props.entry.state === 'finished' ||
    props.entry.state === 'markedDone' ||
    props.entry.state === 'done' ||
    props.entry.state === 'routineOn';

  return (
    <span
      class="flex size-8 shrink-0 items-center justify-center"
      data-suggestion-tile-slot
    >
      <Show
        when={settled()}
        fallback={
          <SuggestionTile
            suggestion={props.entry.suggestion}
            muted={props.entry.state === 'dismissed'}
          />
        }
      >
        <CheckCircleFillIcon class="size-6 text-success" aria-hidden="true" />
      </Show>
    </span>
  );
}
