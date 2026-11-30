import { t } from '@app/lib/i18n';
import XIcon from '@icon/system/regular/x.svg';
import { Button, Dialog, Panel, Spinner } from '@ui';
import { For, type JSX, Match, Show, Switch } from 'solid-js';
import type { SuggestionItemParts } from '../context/suggestions-source';
import type { FeedEntry } from '../core/lists';
import type { Suggestion, SuggestionTarget } from '../core/suggestion';
import { type RowAction, SuggestionMenu } from './suggestion-menu';
import { SuggestionTile } from './suggestion-tile';

/** One part of what the dialog says: a quiet label over its text. */
function Part(props: { label: string; children: JSX.Element }) {
  return (
    <section class="flex min-w-0 flex-col gap-1.5">
      <h3 class="text-xs font-medium text-ink-extra-muted">{props.label}</h3>
      {props.children}
    </section>
  );
}

/** Text a session wrote, with its line breaks. */
function Prose(props: { children: string; muted?: boolean }) {
  return (
    <p
      class="text-sm leading-5 wrap-break-word whitespace-pre-wrap"
      classList={{ 'text-ink': !props.muted, 'text-ink-muted': props.muted }}
    >
      {props.children}
    </p>
  );
}

/** What taking the suggestion up does: its prompt, its routine, or its draft. */
function WhatItDoes(props: { suggestion: Suggestion }) {
  return (
    <Switch>
      <Match
        when={
          props.suggestion.kind === 'prompt' &&
          props.suggestion.runMode === 'background' &&
          props.suggestion
        }
      >
        {(prompt) => (
          <Part label={t('suggestions.dialogRun')}>
            <Prose>{prompt().prompt}</Prose>
          </Part>
        )}
      </Match>
      <Match when={props.suggestion.kind === 'prompt' && props.suggestion}>
        {(prompt) => (
          <Part label={t('suggestions.dialogChat')}>
            <Prose>{prompt().prompt}</Prose>
          </Part>
        )}
      </Match>
      <Match
        when={props.suggestion.kind === 'routine' && props.suggestion.routine}
      >
        {(routine) => (
          <Part label={t('suggestions.dialogRoutine')}>
            <Prose>
              {routine()
                .sentence.map((part) => part.text)
                .join('')}
            </Prose>
            <p class="text-sm text-ink-muted">
              {t('suggestions.routineRuns', { when: routine().when })}
            </p>
          </Part>
        )}
      </Match>
      <Match
        when={props.suggestion.kind === 'entity' && props.suggestion.draft}
      >
        {(draft) => (
          <Part label={t('suggestions.replyDrafted')}>
            <Show when={draft().preview}>
              {(preview) => <Prose muted>{preview()}</Prose>}
            </Show>
          </Part>
        )}
      </Match>
    </Switch>
  );
}

/** Who wrote the message a reply suggestion answers; undefined for any other. */
function fromOf(suggestion: Suggestion): string | undefined {
  return suggestion.kind === 'entity' ? suggestion.from : undefined;
}

/** What a background run will post or send; undefined when nothing. */
function sendsOf(suggestion: Suggestion): string | undefined {
  return suggestion.kind === 'prompt' && suggestion.runMode === 'background'
    ? suggestion.sends
    : undefined;
}

/**
 * A suggestion opened from its row: its title and summary, what taking it up
 * does or sends, the items it is about, and its actions, the main one last.
 * Only what the suggestion has is shown. Its owner closes it before acting,
 * and acts from `onClosed`, once focus is back in the row.
 */
export function SuggestionDialog(props: {
  open: boolean;
  onOpenChange(open: boolean): void;
  /** It has closed and handed focus back to the row. */
  onClosed(): void;
  entry: FeedEntry;
  parts: SuggestionItemParts;
  /** The main action, e.g. Run, Open draft or Stop. */
  primary: RowAction;
  /** The rest, in the "…" menu. */
  more: RowAction[][];
  onOpenAbout(target: SuggestionTarget): void;
}) {
  const suggestion = () => props.entry.suggestion;

  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      onCloseAutoFocus={props.onClosed}
      class="w-[560px]"
      animate
    >
      <Panel depth={2} class="rounded-xl *:max-h-[85vh]">
        <Panel.Body scroll>
          <div
            class="flex flex-col gap-5 p-6"
            data-suggestion-dialog={suggestion().id}
          >
            <header class="flex min-w-0 items-start gap-3.5">
              <SuggestionTile suggestion={suggestion()} />
              <div class="flex min-w-0 flex-1 flex-col gap-1">
                <Dialog.Title class="text-lg leading-6 font-semibold tracking-[-0.02em] wrap-break-word text-ink">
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
              >
                <XIcon class="size-4" aria-hidden="true" />
              </Dialog.CloseButton>
            </header>
            {/* Running it is the approval, so what it sends is read first. */}
            <Show when={sendsOf(suggestion())}>
              {(sends) => (
                <Part label={t('suggestions.dialogSends')}>
                  <p class="text-sm text-ink" data-suggestion-sends>
                    {sends()}
                  </p>
                </Part>
              )}
            </Show>
            <WhatItDoes suggestion={suggestion()} />
            <Show when={suggestion().about.length > 0}>
              <Part label={t('suggestions.dialogAbout')}>
                <ul class="m-0 flex list-none flex-col gap-1 p-0 text-sm">
                  <For each={suggestion().about}>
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
            </Switch>
            <footer class="flex items-center justify-end gap-2">
              <Show when={props.more.length > 0}>
                <SuggestionMenu
                  title={suggestion().title}
                  groups={props.more}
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
