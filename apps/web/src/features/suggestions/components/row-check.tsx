import { t } from '@app/lib/i18n';
import CheckCircleIcon from '@icon/system/fill/check-circle-fill.svg';
import CircleIcon from '@icon/system/regular/circle.svg';
import { Button } from '@ui';
import { Match, Switch } from 'solid-js';
import { checkAction, type FeedEntry } from '../core/lists';
import { SuggestionGlyph } from './suggestion-tile';

/**
 * The start of a row: a circle that finishes it in one press while it waits,
 * a check once it is finished, else its kind's glyph (a run under way says so
 * on its agent line; a routine idea and a dismissed row have nothing to press).
 */
export function RowCheck(props: {
  entry: FeedEntry;
  onMarkDone(): void;
  onDismiss(): void;
}) {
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
      class="flex size-7 shrink-0 items-center justify-center self-center text-ink-disabled"
      data-suggestion-check
    >
      <Switch
        fallback={
          <SuggestionGlyph suggestion={props.entry.suggestion} class="size-4" />
        }
      >
        <Match when={settled()}>
          <CheckCircleIcon class="size-6 text-success" aria-hidden="true" />
        </Match>
        <Match when={action()}>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={label()}
            tooltip={label()}
            disabled={props.entry.busy}
            onClick={() =>
              action() === 'done' ? props.onMarkDone() : props.onDismiss()
            }
            data-suggestion-check-action={action()}
          >
            <CircleIcon class="size-6" aria-hidden="true" />
          </Button>
        </Match>
      </Switch>
    </span>
  );
}
