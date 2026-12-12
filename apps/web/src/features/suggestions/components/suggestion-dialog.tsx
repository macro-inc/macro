import { t } from '@app/lib/i18n';
import { ScrollArea } from '@core/component/ScrollArea';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import PaperPlaneIcon from '@icon/system/regular/paper-plane-tilt.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, Card, Dialog, Panel, Spinner } from '@ui';
import { type Component, For, type JSX, Match, Show, Switch } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { SuggestionItemParts } from '../context/suggestions-source';
import type { FeedEntry } from '../core/lists';
import type { Suggestion, SuggestionTarget } from '../core/suggestion';
import { type RowAction, SuggestionMenu } from './suggestion-menu';
import { SuggestionTile } from './suggestion-tile';

/** What taking a suggestion up makes or does, shown as one card. */
type Work = {
  icon: Component<{ class?: string }>;
  /** What it is: where a run sends, who a reply goes to, when a routine runs. */
  heading: string;
  /** The heading is what a run sends: running it is the approval. */
  sends: boolean;
  /** Its text: the draft, the prompt, the routine; a draft may have none. */
  text?: string;
};

/** The card a suggestion shows, or undefined when taking it up makes nothing to show. */
function workOf(suggestion: Suggestion, settled: boolean): Work | undefined {
  if (suggestion.kind === 'prompt' && suggestion.runMode === 'background') {
    // A finished run's prompt is what it was asked, not what it will do.
    const label = settled
      ? t('suggestions.dialogAsked')
      : t('suggestions.dialogRun');

    return suggestion.sends
      ? {
          icon: PaperPlaneIcon,
          heading: suggestion.sends,
          sends: true,
          text: suggestion.prompt,
        }
      : {
          icon: SparkleIcon,
          heading: label,
          sends: false,
          text: suggestion.prompt,
        };
  }
  if (suggestion.kind === 'prompt') {
    return {
      icon: ChatIcon,
      heading: t('suggestions.dialogChat'),
      sends: false,
      text: suggestion.prompt,
    };
  }
  if (suggestion.kind === 'routine' && suggestion.routine) {
    return {
      icon: ClockIcon,
      heading: t('suggestions.routineRuns', { when: suggestion.routine.when }),
      sends: false,
      text: suggestion.routine.sentence.map((part) => part.text).join(''),
    };
  }
  if (suggestion.kind === 'entity' && suggestion.draft) {
    return {
      icon: EnvelopeIcon,
      heading: suggestion.from
        ? t('suggestions.dialogReplyTo', { name: suggestion.from })
        : t('suggestions.dialogReply'),
      sends: false,
      text: suggestion.draft.preview,
    };
  }

  return undefined;
}

/** The thread a reply's draft is in. */
function draftThread(suggestion: Suggestion): SuggestionTarget | undefined {
  return suggestion.kind === 'entity' && suggestion.draft
    ? {
        entityType: suggestion.draft.entityType,
        entityId: suggestion.draft.entityId,
      }
    : undefined;
}

/**
 * The items a suggestion is about, without the thread its draft card names.
 * A citation of one message in that thread stays: it opens that message.
 */
function aboutBesidesThread(suggestion: Suggestion): SuggestionTarget[] {
  const thread = draftThread(suggestion);
  if (!thread) return suggestion.about;

  return suggestion.about.filter(
    (target) =>
      target.partId !== undefined ||
      target.entityType !== thread.entityType ||
      target.entityId !== thread.entityId
  );
}

/** Who wrote the message a reply suggestion answers, when no draft card names them. */
function fromOf(suggestion: Suggestion): string | undefined {
  return suggestion.kind === 'entity' && !suggestion.draft
    ? suggestion.from
    : undefined;
}

/** The line a finished run reported, else its summary. */
function reportOf(suggestion: Suggestion): string {
  return (
    (suggestion.kind === 'prompt' && suggestion.runMode === 'background'
      ? suggestion.run?.report
      : undefined) ?? suggestion.summary
  );
}

function isSettled(entry: FeedEntry): boolean {
  return entry.state === 'done' || entry.state === 'finished';
}

/** How the suggestion stands: a run under way or failed, a failed action, or what a finished run did. */
function StatusLine(props: { entry: FeedEntry; primary: RowAction }) {
  return (
    <Switch>
      <Match when={props.entry.failed || props.entry.changed}>
        <p role="status" class="text-sm text-failure">
          {props.entry.changed
            ? t('suggestions.suggestionChanged')
            : t('suggestions.actionFailed')}
        </p>
      </Match>
      <Match when={props.entry.state === 'running'}>
        <p class="flex items-center gap-2 text-sm text-ink-muted">
          <Spinner size="sm" decorative class="size-4" />
          {props.primary.busy
            ? t('suggestions.stoppingNow')
            : t('suggestions.runningNow')}
        </p>
      </Match>
      <Match when={props.entry.state === 'failed'}>
        <p class="text-sm text-failure">{t('suggestions.runFailed')}</p>
      </Match>
      <Match when={isSettled(props.entry)}>
        <p class="flex items-start gap-2 text-sm text-ink">
          <CheckCircleIcon
            class="mt-0.5 size-4 shrink-0 text-success"
            aria-hidden="true"
          />
          {reportOf(props.entry.suggestion)}
        </p>
      </Match>
    </Switch>
  );
}

/** One part of what the dialog says: a quiet label over its content. */
function Part(props: { label: string; children: JSX.Element }) {
  return (
    <section class="flex min-w-0 flex-col gap-1.5">
      <h3 class="text-xs font-medium text-ink-extra-muted">{props.label}</h3>
      {props.children}
    </section>
  );
}

/**
 * A suggestion opened from its row: its title and summary, then what taking
 * it up makes (a reply, a run, a chat, a routine) as one card headed by who it
 * goes to or what it sends, with how a run stands in the card's footer. Then
 * the items it is about, and its actions: the one that takes it away on the
 * left, the rest in "…", the main one last. Its owner closes it before
 * acting, and acts from `onClosed`, once focus is back in the row.
 */
export function SuggestionDialog(props: {
  open: boolean;
  onOpenChange(open: boolean): void;
  /** It has closed and handed focus back to the row. */
  onClosed(): void;
  entry: FeedEntry;
  parts: SuggestionItemParts;
  /** The main action, e.g. Run, Open draft, Stop or Open. */
  primary: RowAction;
  /** The rest, in groups; the destructive one shows as its own button. */
  more: RowAction[][];
  onOpenAbout(target: SuggestionTarget): void;
}) {
  const suggestion = () => props.entry.suggestion;
  const work = () => workOf(suggestion(), isSettled(props.entry));
  const thread = () => draftThread(suggestion());
  const about = () => aboutBesidesThread(suggestion());
  const away = () => props.more.flat().find((action) => action.destructive);
  const menu = () =>
    props.more
      .map((group) => group.filter((action) => !action.destructive))
      .filter((group) => group.length > 0);
  const status = () =>
    props.entry.state !== 'open' || props.entry.failed || props.entry.changed;

  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      onCloseAutoFocus={props.onClosed}
      class="w-[520px]"
      animate
    >
      <Panel depth={2} class="rounded-xl *:max-h-[85vh]">
        <Panel.Body scroll>
          <div
            class="flex flex-col gap-4 p-5"
            data-suggestion-dialog={suggestion().id}
          >
            <header class="flex min-w-0 items-start gap-3">
              <SuggestionTile suggestion={suggestion()} />
              <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                <Dialog.Title class="text-base leading-6 font-semibold wrap-break-word text-ink">
                  {suggestion().title}
                </Dialog.Title>
                <Dialog.Description class="text-sm wrap-break-word text-ink-muted">
                  {suggestion().summary}
                </Dialog.Description>
              </div>
              <Dialog.CloseButton
                as={Button}
                variant="ghost"
                size="icon-sm"
                aria-label={t('common.close')}
                class="shrink-0"
              >
                <XIcon class="size-4" aria-hidden="true" />
              </Dialog.CloseButton>
            </header>
            <Show
              when={work()}
              fallback={
                <Show when={status()}>
                  <StatusLine entry={props.entry} primary={props.primary} />
                </Show>
              }
            >
              {(work) => (
                <Card variant="filled" offset={1} data-suggestion-work>
                  <Card.Header
                    class="flex-row items-center gap-2 px-3 py-2.5"
                    classList={{ 'border-b border-edge-muted': !!work().text }}
                  >
                    <Dynamic
                      component={work().icon}
                      class="size-4 shrink-0 text-ink-muted"
                    />
                    {/* Running it is the approval, so what it sends heads the card. */}
                    <span
                      class="min-w-0 flex-1 text-sm font-medium text-ink"
                      data-suggestion-sends={work().sends ? '' : undefined}
                    >
                      {work().heading}
                    </span>
                    <Show when={thread()}>
                      {(thread) => (
                        <span class="flex max-w-[45%] min-w-0 text-xs text-ink-muted">
                          <props.parts.Source
                            target={thread()}
                            onOpen={() => props.onOpenAbout(thread())}
                          />
                        </span>
                      )}
                    </Show>
                  </Card.Header>
                  <Show when={work().text}>
                    {(text) => (
                      // The draft holds nothing focusable, so the region takes
                      // focus itself and a long draft scrolls with the keyboard.
                      <ScrollArea.Root class="w-full max-h-64">
                        <ScrollArea.Viewport
                          tabIndex={0}
                          role="region"
                          aria-label={work().heading}
                          class="flex-auto outline-none focus-visible:ring focus-visible:ring-inset focus-visible:ring-accent"
                        >
                          <div>
                            <Card.Body>
                              <p
                                class="text-sm leading-5 wrap-break-word whitespace-pre-wrap"
                                classList={{
                                  'text-ink': !work().sends,
                                  'text-ink-muted': work().sends,
                                }}
                              >
                                {text()}
                              </p>
                            </Card.Body>
                          </div>
                        </ScrollArea.Viewport>
                        <ScrollArea.Scrollbar />
                      </ScrollArea.Root>
                    )}
                  </Show>
                  <Show when={status()}>
                    <Card.Footer class="justify-start">
                      <StatusLine entry={props.entry} primary={props.primary} />
                    </Card.Footer>
                  </Show>
                </Card>
              )}
            </Show>
            <Show when={about().length > 0}>
              <Part label={t('suggestions.dialogAbout')}>
                <ul class="m-0 flex list-none flex-col gap-1 p-0 text-sm text-ink-muted">
                  <For each={about()}>
                    {(target, index) => (
                      <li class="flex min-w-0">
                        <props.parts.Source
                          target={target}
                          from={
                            index() === 0 ? fromOf(suggestion()) : undefined
                          }
                          onOpen={() => props.onOpenAbout(target)}
                        />
                      </li>
                    )}
                  </For>
                </ul>
              </Part>
            </Show>
            <footer class="flex items-center gap-2">
              <Show when={away()}>
                {(away) => (
                  <Button
                    variant="ghost"
                    size="sm"
                    loading={away().busy}
                    disabled={away().disabled}
                    onClick={away().run}
                    class="text-failure-ink"
                    data-suggestion-away
                  >
                    {away().label}
                  </Button>
                )}
              </Show>
              <span class="flex-1" />
              <Show when={menu().length > 0}>
                <SuggestionMenu
                  title={suggestion().title}
                  groups={menu()}
                  size="icon-sm"
                />
              </Show>
              <Button
                variant="primary"
                size="sm"
                loading={props.primary.busy}
                disabled={props.primary.disabled}
                onClick={props.primary.run}
                data-suggestion-primary
              >
                {props.primary.label}
              </Button>
            </footer>
          </div>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
