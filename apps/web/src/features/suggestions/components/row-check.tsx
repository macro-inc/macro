import { t } from '@app/lib/i18n';
import CheckCircleIcon from '@icon/system/fill/check-circle-fill.svg';
import CircleIcon from '@icon/system/regular/circle.svg';
import { Button, Spinner } from '@ui';
import { Match, Switch } from 'solid-js';
import type { FeedEntry } from '../core/lists';
import { doneWhenTakenUp } from '../core/suggestion';
import { SuggestionGlyph } from './suggestion-tile';

/**
 * Whether one press of a row's circle can finish it: the server marks done
 * only what taking up finishes. A run that hasn't started and a reply still
 * unanswered are dismissed instead; a routine idea, which can't come back,
 * has no circle.
 */
function checkAction(entry: FeedEntry): 'done' | 'dismiss' | undefined {
  if (entry.state !== 'open' && entry.state !== 'failed') return undefined;
  if (entry.suggestion.kind === 'routine') return undefined;

  return doneWhenTakenUp(entry.suggestion) ? 'done' : 'dismiss';
}

/**
 * The start of a row: a circle that finishes it in one press while it waits,
 * else how it stands: running, finished, or its kind's glyph once dismissed.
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
        <Match when={props.entry.state === 'running'}>
          <Spinner size="sm" decorative class="size-4" />
        </Match>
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
