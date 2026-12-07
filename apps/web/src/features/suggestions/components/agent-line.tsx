import { t } from '@app/lib/i18n';
import ClockIcon from '@icon/system/regular/clock.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import WarningCircleIcon from '@icon/system/regular/warning-circle.svg';
import { Button, cn, Spinner } from '@ui';
import { type Component, Match, Show, Switch } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { type FeedEntry, waits } from '../core/lists';
import type { Suggestion } from '../core/suggestion';
import { Cut } from './cut';
import type { RowAction } from './suggestion-menu';

/** What Macro would do for a suggestion, in one line. */
type AgentWork = {
  icon: Component<{ class?: string }>;
  /** What a run will post or send, and where: it leads the line. */
  sends?: string;
  text: string;
};

/** The work a suggestion offers: a run, a chat, a drafted reply or a routine. */
function agentWork(suggestion: Suggestion): AgentWork | undefined {
  if (suggestion.kind === 'prompt') {
    return {
      icon: SparkleIcon,
      sends: suggestion.runMode === 'background' ? suggestion.sends : undefined,
      text: suggestion.prompt,
    };
  }
  if (suggestion.kind === 'routine') {
    if (!suggestion.routine) return undefined;

    return {
      icon: ClockIcon,
      text: t('suggestions.routineRuns', { when: suggestion.routine.when }),
    };
  }
  if (!suggestion.draft) return undefined;

  return {
    icon: EnvelopeIcon,
    text: suggestion.draft.preview
      ? t('suggestions.replyDraftedPreview', {
          preview: suggestion.draft.preview,
        })
      : t('suggestions.replyDrafted'),
  };
}

/** Whether a row has work for Macro that waits on the person, or runs. */
export function hasAgentLine(entry: FeedEntry): boolean {
  return waits(entry) && !!agentWork(entry.suggestion);
}

/** Asked to stop and not yet stopped. */
export function stopping(suggestion: Suggestion): boolean {
  return (
    suggestion.kind === 'prompt' &&
    suggestion.runMode === 'background' &&
    !!suggestion.run?.stopping
  );
}

/**
 * The line under a row for the work Macro would do: what a run sends first
 * and in full, so it is read before Run, which is the approval, then its
 * prompt cut to one line, or how its run stands. Pressing the text opens the whole of it in
 * the row's dialog; the button takes it up, or stops its run.
 */
export function AgentLine(props: {
  entry: FeedEntry;
  /** Run, Retry, Stop, Open chat, Open draft or Turn on. */
  primary: RowAction;
  onDetails(): void;
}) {
  const suggestion = () => props.entry.suggestion;
  const work = () => agentWork(suggestion());
  // Starting a run is the line's main action; the rest open something.
  const runs = () => {
    const shown = suggestion();

    return (
      shown.kind === 'prompt' &&
      shown.runMode === 'background' &&
      props.entry.state !== 'running'
    );
  };

  return (
    <Show when={work()}>
      {(work) => (
        <div
          class="mx-4 -mt-3.5 flex items-center gap-2 rounded-b-[14px] border border-edge pt-5.5 pr-2 pb-2 pl-3.5 text-[13px] leading-[18px]"
          data-suggestion-agent
        >
          <span
            class={cn(
              'flex size-4 shrink-0 items-center justify-center',
              props.entry.state === 'failed' ? 'text-failure' : 'text-ink-muted'
            )}
            aria-hidden="true"
          >
            <Switch
              fallback={<Dynamic component={work().icon} class="size-4" />}
            >
              <Match when={props.entry.state === 'running'}>
                <Spinner size="sm" decorative class="size-4" />
              </Match>
              <Match when={props.entry.state === 'failed'}>
                <WarningCircleIcon class="size-4" />
              </Match>
            </Switch>
          </span>
          <span class="flex min-w-0 flex-1">
            <Cut>
              <button
                type="button"
                class={cn(
                  'flex min-w-0 flex-1 flex-wrap rounded-sm text-left outline-none focus-visible:ring-2 focus-visible:ring-edge-focus',
                  props.entry.state === 'failed'
                    ? 'text-failure'
                    : 'text-ink-muted not-touch:hover:text-ink'
                )}
                aria-haspopup="dialog"
                onClick={props.onDetails}
                data-suggestion-details
              >
                {/* Never cut: it wraps, and the rest moves under it. */}
                <Show when={work().sends}>
                  {(sends) => (
                    <>
                      <span
                        class="min-w-0 wrap-break-word text-ink"
                        data-suggestion-sends
                      >
                        {sends()}
                      </span>
                      <span class="whitespace-pre">{' · '}</span>
                    </>
                  )}
                </Show>
                <span class="min-w-24 flex-1 truncate">
                  <Switch fallback={work().text}>
                    <Match when={props.entry.state === 'running'}>
                      {stopping(suggestion())
                        ? t('suggestions.stoppingNow')
                        : t('suggestions.runningNow')}
                    </Match>
                    <Match when={props.entry.state === 'failed'}>
                      {t('suggestions.runFailed')}
                    </Match>
                  </Switch>
                </span>
              </button>
            </Cut>
          </span>
          <Button
            variant={runs() ? 'primary' : 'secondary'}
            size="sm"
            loading={props.primary.busy}
            disabled={props.primary.disabled}
            onClick={props.primary.run}
            data-suggestion-agent-action
          >
            {props.primary.label}
          </Button>
        </div>
      )}
    </Show>
  );
}
