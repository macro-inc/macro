import { t } from '@app/lib/i18n';
import CheckCircleFillIcon from '@icon/system/fill/check-circle-fill.svg';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import XCircleIcon from '@icon/system/regular/x-circle.svg';
import { Button, cn } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import { checkAction, type FeedEntry } from '../core/lists';
import {
  SuggestionGlyph,
  SuggestionTile,
  SuggestionTint,
} from './suggestion-tile';

/**
 * The start of a row: its tile, in its own colour. While the row waits the
 * tile is also its checkbox: under the pointer or keyboard focus its glyph
 * gives way to what one press does, which finishes the row. A finished row
 * shows a check; a run under way, a routine idea and a dismissed row have
 * nothing to press, so theirs is only a tile.
 */
export function RowCheck(props: {
  entry: FeedEntry;
  onMarkDone(): void;
  onDismiss(): void;
}) {
  const suggestion = () => props.entry.suggestion;
  const action = () => checkAction(props.entry);
  const label = () =>
    action() === 'done' ? t('suggestions.markDone') : t('suggestions.dismiss');
  const settled = () =>
    props.entry.state === 'finished' ||
    props.entry.state === 'markedDone' ||
    props.entry.state === 'done' ||
    props.entry.state === 'routineOn';

  return (
    <span
      class="flex size-8 shrink-0 items-center justify-center"
      data-suggestion-check
    >
      <Switch
        fallback={
          <SuggestionTile
            suggestion={suggestion()}
            muted={props.entry.state === 'dismissed'}
          />
        }
      >
        <Match when={settled()}>
          <CheckCircleFillIcon class="size-6 text-success" aria-hidden="true" />
        </Match>
        <Match when={action()}>
          <SuggestionTile suggestion={suggestion()}>
            <Button
              variant="ghost"
              size="icon-md"
              class="group/check rounded-lg"
              aria-label={label()}
              tooltip={{ content: label(), placement: 'left' }}
              disabled={props.entry.busy}
              onClick={() =>
                action() === 'done' ? props.onMarkDone() : props.onDismiss()
              }
              data-suggestion-check-action={action()}
            >
              <SuggestionTint
                suggestion={suggestion()}
                class={cn(
                  !props.entry.busy &&
                    'not-touch:group-hover/check:hidden group-focus-visible/check:hidden'
                )}
                data-suggestion-tile-glyph
              >
                <SuggestionGlyph suggestion={suggestion()} class="size-4" />
              </SuggestionTint>
              <Show when={!props.entry.busy}>
                <SuggestionTint
                  suggestion={suggestion()}
                  class="hidden not-touch:group-hover/check:flex group-focus-visible/check:flex"
                  data-suggestion-tile-does
                >
                  <Show
                    when={action() === 'done'}
                    fallback={<XCircleIcon class="size-6" aria-hidden="true" />}
                  >
                    <CheckCircleIcon class="size-6" aria-hidden="true" />
                  </Show>
                </SuggestionTint>
              </Show>
            </Button>
          </SuggestionTile>
        </Match>
      </Switch>
    </span>
  );
}
