import { formatLocale, t } from '@app/lib/i18n';
import { onElementConnect } from '@core/util/onElementConnect';
import CaretUpIcon from '@icon/system/regular/caret-up.svg';
import { Button, cn, Item, Layer, ToggleSwitch } from '@ui';
import { CollapseTransition } from '@ui/components/CollapseTransition';
import {
  createContext,
  createEffect,
  type JSX,
  Match,
  onCleanup,
  Show,
  Switch,
  useContext,
} from 'solid-js';
import { match } from 'ts-pattern';
import type { SuggestionItemParts } from '../context/suggestions-source';
import { type FeedEntry, savedRoutineId, waits } from '../core/lists';
import {
  doneWhenTakenUp,
  type Suggestion,
  type SuggestionTarget,
} from '../core/suggestion';
import { AboutPills } from './about-pills';
import { AgentLine, hasAgentLine, stopping } from './agent-line';
import { Cut } from './cut';
import { RowCheck } from './row-check';
import { SuggestionDialog } from './suggestion-dialog';
import { type RowAction, SuggestionMenu } from './suggestion-menu';
import { ageLabel } from './waiting';

export type SuggestionRowProps = {
  entry: FeedEntry;
  parts: SuggestionItemParts;
  /** Whether a turned-on row's saved routine is on; undefined while unknown. */
  routineEnabled?: boolean;
  /** A row that waits or runs shows its whole summary and its items. */
  expanded: boolean;
  onExpandedChange(expanded: boolean): void;
  /**
   * Whether its dialog is open. The view holds it, as it does `expanded`, so
   * a row made anew when a feed read moves it to another section keeps both.
   */
  dialogOpen: boolean;
  onDialogOpenChange(open: boolean): void;
  /**
   * Take it up: run it, open its chat or item, or turn its routine on.
   * `suggestion` is the one the person pressed it on, whose version is what
   * they approved, even if the feed changed while the dialog closed.
   */
  onAccept(suggestion: Suggestion): void;
  /** Look at what Macro would do, or is doing, without taking it up. */
  onLook(): void;
  /** Open what a settled one left. */
  onOpen(): void;
  /** Take it up without opening anything: the person has dealt with it. */
  /** Mark the version its menu or dialog showed done. */
  onMarkDone(suggestion: Suggestion): void;
  onUndoDone(): void;
  /** Stop its run and keep it. */
  onStop(): void;
  onDismiss(): void;
  onUndoDismiss(): void;
  onRoutineEnabled(enabled: boolean): void;
  /** Open one of the items it is about, from the open row or its dialog. */
  onOpenAbout(target: SuggestionTarget): void;
};

/** A line that says how a row stands in its own ink: a failure, or a note. */
type LineTone = 'failure' | 'muted';

/**
 * A row's second line: smaller and much lighter than its title, on one line.
 * The light ink darkens a step while the row is pointed at or focused, so it
 * keeps 4.5:1 on the row's hover fill; a line in a tone of its own keeps it.
 */
function RowLine(props: { tone?: LineTone; children: JSX.Element }) {
  return (
    <Cut>
      <Item.Description
        class={cn(
          'flex min-w-0 items-center gap-1.5 truncate text-[13px] leading-[18px]',
          match(props.tone)
            .with('failure', () => 'text-failure')
            .with('muted', () => 'text-ink-muted')
            .with(
              undefined,
              () =>
                'text-ink-disabled group-has-focus-visible/suggestion:text-ink-subtle not-touch:group-hover/suggestion:text-ink-subtle'
            )
            .exhaustive()
        )}
      >
        {props.children}
      </Item.Description>
    </Cut>
  );
}

/** The line a background run wrote saying what it did; undefined until then. */
function runReport(suggestion: Suggestion): string | undefined {
  if (suggestion.kind !== 'prompt' || suggestion.runMode !== 'background') {
    return undefined;
  }

  return suggestion.run?.report;
}

/** A routine's sentence as plain text; undefined once its routine is gone. */
function routineSentence(suggestion: Suggestion): string | undefined {
  if (suggestion.kind !== 'routine') return undefined;

  const text = suggestion.routine?.sentence.map((part) => part.text).join('');
  return text?.trim() ? text : undefined;
}

/** The item a to-do is about and who wrote; its summary when it names none. */
function ItemLine(props: {
  suggestion: Suggestion;
  parts: SuggestionItemParts;
}) {
  const summary = () => (
    <span class="truncate">{props.suggestion.summary}</span>
  );

  return (
    <RowLine>
      <Show when={props.suggestion.about[0]} fallback={summary()}>
        {(target) => (
          <props.parts.Source
            target={target()}
            from={
              props.suggestion.kind === 'entity'
                ? props.suggestion.from
                : undefined
            }
            fallback={summary()}
          />
        )}
      </Show>
    </RowLine>
  );
}

/**
 * The line under the title, for the row's state. A run under way or failed
 * says so on the row's agent line, beside its Stop or Retry.
 */
function StateLine(props: SuggestionRowProps) {
  const suggestion = () => props.entry.suggestion;

  return (
    <Switch>
      <Match when={props.entry.state === 'dismissed' && props.entry.failed}>
        <RowLine tone="failure">
          <span role="alert" class="truncate">
            {t('suggestions.undoFailed')}
          </span>
        </RowLine>
      </Match>
      <Match when={props.entry.failed}>
        <RowLine tone="failure">
          <span role="alert" class="truncate">
            {t('suggestions.actionFailed')}
          </span>
        </RowLine>
      </Match>
      <Match when={props.entry.changed}>
        <RowLine tone="muted">
          <span role="status" class="truncate" data-suggestion-changed>
            {t('suggestions.suggestionChanged')}
          </span>
        </RowLine>
      </Match>
      <Match when={props.entry.state === 'dismissed'}>
        <RowLine>
          <span class="truncate">
            {t(
              suggestion().status === 'running'
                ? 'suggestions.dismissedAndStopped'
                : 'suggestions.dismissed'
            )}
          </span>
        </RowLine>
      </Match>
      <Match when={props.entry.state === 'markedDone'}>
        <RowLine>
          <span class="truncate">{t('suggestions.doneJustNow')}</span>
        </RowLine>
      </Match>
      <Match
        when={
          props.entry.state === 'routineOn' && props.routineEnabled === false
        }
      >
        <RowLine>
          <span class="size-1.5 shrink-0 rounded-full bg-ink-placeholder" />
          <span class="truncate">{t('suggestions.routineOffLine')}</span>
        </RowLine>
      </Match>
      <Match when={props.entry.state === 'routineOn'}>
        <RowLine>
          <span class="size-1.5 shrink-0 rounded-full bg-success" />
          <span class="truncate">
            <Show
              when={routineWhen(suggestion())}
              fallback={t('suggestions.routineAdded')}
            >
              {(when) => t('suggestions.routineRuns', { when: when() })}
            </Show>
          </span>
        </RowLine>
      </Match>
      <Match when={props.entry.state === 'finished'}>
        <RowLine>
          <span class="truncate" data-suggestion-report>
            {runReport(suggestion()) ?? suggestion().summary}
          </span>
        </RowLine>
      </Match>
      <Match when={props.entry.state === 'done'}>
        <RowLine>
          <span class="truncate">
            {runReport(suggestion()) ??
              routineSentence(suggestion()) ??
              suggestion().summary}
          </span>
        </RowLine>
      </Match>
      <Match when={suggestion().kind === 'entity'}>
        <ItemLine suggestion={suggestion()} parts={props.parts} />
      </Match>
      <Match when={true}>
        <RowLine>
          <span class="truncate">
            {routineSentence(suggestion()) ?? suggestion().summary}
          </span>
        </RowLine>
      </Match>
    </Switch>
  );
}

/** When a routine suggestion's routine runs, e.g. "Fridays at 9:00 AM". */
function routineWhen(suggestion: Suggestion): string | undefined {
  return suggestion.kind === 'routine' ? suggestion.routine?.when : undefined;
}

/** What pressing an open or failed Macro row's button is called. */
function acceptLabel(entry: FeedEntry): string {
  const suggestion = entry.suggestion;
  if (suggestion.kind === 'routine') return t('suggestions.turnOn');
  if (suggestion.kind === 'prompt' && suggestion.runMode === 'composer') {
    return t('suggestions.openInChat');
  }
  if (suggestion.kind === 'entity') {
    return suggestion.draft
      ? t('suggestions.openDraft')
      : t('suggestions.openItem');
  }

  return entry.state === 'failed'
    ? t('suggestions.runAgain')
    : t('suggestions.run');
}

/** What the label of a running row's Look says: its session, while one is under way. */
function lookLabel(suggestion: Suggestion): string | undefined {
  if (suggestion.kind === 'routine') return t('suggestions.reviewRoutine');
  if (suggestion.kind !== 'prompt' || suggestion.runMode !== 'background') {
    return undefined;
  }

  return suggestion.status === 'running'
    ? t('suggestions.openSession')
    : t('suggestions.editInChat');
}

/** A waiting or running row's main action and the rest, in groups. */
type RowActions = { primary: RowAction; more: RowAction[][] };

/**
 * The same actions, each closing the dialog it is pressed in first: `close`
 * closes it and runs the action once the dialog has handed focus back.
 */
function closingFirst(
  actions: RowActions,
  close: (action: RowAction) => void
): RowActions {
  const closing = (action: RowAction): RowAction => ({
    ...action,
    run: () => close(action),
  });

  return {
    primary: closing(actions.primary),
    more: actions.more.map((group) => group.map(closing)),
  };
}

/**
 * A waiting or running row's actions: the main one (take it up, or stop its
 * run), then the rest in groups for its "…" menu: looking without taking it
 * up, then marking it done and dismissing it.
 */
function rowActions(
  props: SuggestionRowProps,
  pressed: () => void
): RowActions {
  const entry = props.entry;
  const suggestion = entry.suggestion;
  const running = entry.state === 'running';
  const look = lookLabel(suggestion);
  const dismiss: RowAction = {
    label: running ? t('suggestions.stopAndDismiss') : t('suggestions.dismiss'),
    destructive: true,
    run: () => {
      pressed();
      props.onDismiss();
    },
  };
  const markDone: RowAction | undefined =
    !running && doneWhenTakenUp(suggestion)
      ? {
          label: t('suggestions.markDone'),
          disabled: entry.busy,
          run: () => {
            pressed();
            props.onMarkDone(suggestion);
          },
        }
      : undefined;
  const primary: RowAction = running
    ? {
        label: t('suggestions.stop'),
        busy: entry.busy || stopping(suggestion),
        disabled: stopping(suggestion),
        run: props.onStop,
      }
    : {
        label: acceptLabel(entry),
        busy: entry.busy,
        run: () => props.onAccept(suggestion),
      };

  return {
    primary,
    more: [
      look ? [{ label: look, run: props.onLook }] : [],
      markDone ? [markDone, dismiss] : [dismiss],
    ].filter((group) => group.length > 0),
  };
}

/** What pressing a settled row's text does, if anything. */
function settledPress(props: SuggestionRowProps): (() => void) | undefined {
  return props.entry.state === 'dismissed' ? undefined : props.onOpen;
}

/**
 * The row's controls. `hover` shows only while the row is pointed at or
 * focused, in room it keeps while hidden so nothing moves. With a `time`,
 * the time stands where they are at rest; without one, `children` stay in
 * view after them. `after` is always in view, last.
 */
function RowEnd(props: {
  time?: string;
  hover?: JSX.Element;
  children?: JSX.Element;
  after?: JSX.Element;
}) {
  const reveal =
    'opacity-0 transition-opacity group-focus-within/suggestion:opacity-100 not-touch:group-hover/suggestion:opacity-100 has-[[data-expanded]]:opacity-100';

  return (
    <Item.Actions
      class="ml-2 h-10 justify-end gap-2 self-start"
      data-suggestion-end
    >
      <Show
        when={props.time}
        fallback={
          <>
            <span
              class={cn('flex items-center gap-0.5', reveal)}
              data-suggestion-hover
            >
              {props.hover}
            </span>
            {props.children}
          </>
        }
      >
        {(time) => (
          // One cell holds both, so the row keeps room for the wider of the
          // time and the controls and a cut title never runs into either.
          <span class="grid items-center justify-items-end">
            <span
              class={cn(
                'col-start-1 row-start-1 flex items-center gap-2',
                reveal
              )}
              data-suggestion-hover
            >
              <span class="flex items-center gap-0.5">{props.hover}</span>
              {props.children}
            </span>
            <span
              class="pointer-events-none col-start-1 row-start-1 text-xs leading-4 font-medium whitespace-nowrap text-ink-disabled transition-opacity group-focus-within/suggestion:opacity-0 group-has-[[data-expanded]]/suggestion:opacity-0 not-touch:group-hover/suggestion:opacity-0"
              data-suggestion-time
            >
              {time()}
            </span>
          </span>
        )}
      </Show>
      {props.after}
    </Item.Actions>
  );
}

/**
 * The focus a pressed Mark done or Dismiss leaves behind when its row settles.
 * The control that replaces it (Undo) takes it, once, unless the person has
 * moved on: pressed or focused something outside the row meanwhile.
 */
type FocusHandoff = {
  pressed(): void;
  take(element: HTMLElement, ready: () => boolean): void;
};

const FocusHandoffContext = createContext<FocusHandoff>();

function createFocusHandoff(row: () => HTMLElement | undefined): FocusHandoff {
  let armed = false;
  const leftRow = (event: Event) => {
    if (!(event.target instanceof Node) || !row()?.contains(event.target)) {
      armed = false;
    }
  };
  document.addEventListener('pointerdown', leftRow, true);
  document.addEventListener('focusin', leftRow, true);
  onCleanup(() => {
    document.removeEventListener('pointerdown', leftRow, true);
    document.removeEventListener('focusin', leftRow, true);
  });

  return {
    pressed: () => {
      armed = true;
    },
    // A control mounts disabled while its row is busy, and a disabled
    // control can't take focus: it takes it once it can be pressed.
    take: (element, ready) =>
      onElementConnect(element, () => {
        createEffect(() => {
          if (!ready() || !armed) return;
          armed = false;
          const active = document.activeElement;
          if (!active || active === document.body) element.focus();
        });
      }),
  };
}

/** A done row's time, in the interface language. */
function doneTime(at: string): string {
  return new Intl.DateTimeFormat(formatLocale(), { timeStyle: 'short' }).format(
    new Date(at)
  );
}

/** The right side of the row, for its state. */
function StateEnd(props: SuggestionRowProps & { actions(): RowActions }) {
  const handoff = useContext(FocusHandoffContext);
  const takeLostFocus = (element: HTMLElement) =>
    handoff?.take(element, () => !props.entry.busy);
  const suggestion = () => props.entry.suggestion;
  const routineId = () => savedRoutineId(suggestion());
  // A row with no agent line that taking up doesn't finish (a reply with
  // nothing drafted) is taken up from the opened row: its button is its main
  // action, not a look at its item.
  const takesOn = () =>
    !hasAgentLine(props.entry) && !doneWhenTakenUp(suggestion());

  return (
    <Switch>
      <Match when={props.entry.state === 'done'}>
        <RowEnd>
          <span
            class="text-xs leading-4 font-medium whitespace-nowrap text-ink-disabled group-has-focus-visible/suggestion:text-ink-subtle not-touch:group-hover/suggestion:text-ink-subtle"
            data-suggestion-time
          >
            {doneTime(suggestion().stateChangedAt)}
          </span>
        </RowEnd>
      </Match>
      <Match when={props.entry.state === 'dismissed'}>
        <RowEnd>
          {/* A routine suggestion leaves with its idea, which the server can't bring back. */}
          <Show when={suggestion().kind !== 'routine'}>
            <Button
              ref={takeLostFocus}
              variant="ghost"
              size="sm"
              loading={props.entry.busy}
              onClick={props.onUndoDismiss}
              data-suggestion-undo
            >
              {t('suggestions.undo')}
            </Button>
          </Show>
        </RowEnd>
      </Match>
      <Match when={props.entry.state === 'markedDone'}>
        <RowEnd>
          <Show when={props.entry.canUndo}>
            <Button
              ref={takeLostFocus}
              variant="secondary"
              size="sm"
              loading={props.entry.busy}
              onClick={props.onUndoDone}
              data-suggestion-undo
            >
              {t('suggestions.undo')}
            </Button>
          </Show>
        </RowEnd>
      </Match>
      <Match when={props.entry.state === 'routineOn'}>
        <RowEnd>
          <Show when={routineId()}>
            <Button
              variant="ghost"
              size="sm"
              onClick={props.onOpen}
              data-suggestion-edit
            >
              {t('suggestions.editRoutine')}
            </Button>
            <ToggleSwitch
              checked={props.routineEnabled ?? true}
              onChange={props.onRoutineEnabled}
              label={t('suggestions.routineSwitch', {
                title: suggestion().title,
              })}
              labelClass="sr-only"
              data-suggestion-switch
            />
          </Show>
        </RowEnd>
      </Match>
      <Match when={props.entry.state === 'finished'}>
        <RowEnd>
          <Button
            variant="secondary"
            size="sm"
            loading={props.entry.busy}
            onClick={props.onOpen}
            data-suggestion-open
          >
            {t('suggestions.openItem')}
          </Button>
        </RowEnd>
      </Match>
      <Match when={true}>
        <RowEnd
          time={
            suggestion().kind === 'entity' && props.entry.state === 'open'
              ? ageLabel(suggestion())
              : undefined
          }
          hover={
            <SuggestionMenu
              title={suggestion().title}
              groups={props.actions().more}
              size="icon-sm"
            />
          }
          after={
            <>
              <Show when={props.expanded}>
                <Switch>
                  <Match when={takesOn()}>
                    <Button
                      variant="secondary"
                      size="sm"
                      loading={props.entry.busy}
                      onClick={() => props.actions().primary.run()}
                      data-suggestion-take-up
                    >
                      {props.actions().primary.label}
                    </Button>
                  </Match>
                  <Match when={suggestion().about[0]}>
                    {(target) => (
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => props.onOpenAbout(target())}
                        data-suggestion-open-about
                      >
                        {t('suggestions.openItem')}
                      </Button>
                    )}
                  </Match>
                </Switch>
              </Show>
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label={
                  props.expanded
                    ? t('suggestions.showLess')
                    : t('suggestions.showMore')
                }
                aria-expanded={props.expanded}
                onClick={() => props.onExpandedChange(!props.expanded)}
                data-suggestion-expand
              >
                <CaretUpIcon
                  class={cn(
                    'size-4 transition-transform',
                    props.expanded && 'rotate-180'
                  )}
                  aria-hidden="true"
                />
              </Button>
            </>
          }
        />
      </Match>
    </Switch>
  );
}

/**
 * One suggestion as a row: a card with a tile in its colour that finishes it
 * in one press, its title over one light line, and its controls. Pressing a row that waits or runs
 * opens it in place, to its whole summary, the items it is about as pills,
 * and Open for the first of them. Work Macro would do for it stays in view
 * on a strip tucked under the card, with what a run sends first and its Run, which is
 * the approval; pressing that line's text opens the row's dialog, with the
 * whole prompt or draft. Pressing a finished row opens its dialog, and any
 * other settled row what it left.
 */
export function SuggestionRow(props: SuggestionRowProps) {
  let row: HTMLDivElement | undefined;
  const handoff = createFocusHandoff(() => row);
  const dialogOpen = () => props.dialogOpen;
  const setDialogOpen = (open: boolean) => props.onDialogOpenChange(open);
  // What the dialog was closed to do, run once it has handed focus back.
  let afterClose: (() => void) | undefined;
  const closeThen = (run: () => void) => {
    afterClose = run;
    setDialogOpen(false);
  };
  // The dialog has no trigger for Kobalte to hand focus back to, so what
  // opened it takes it (the agent line's text, or a settled row's title),
  // before the action runs and moves it on. Focus the person already moved
  // out of this dialog (another row, another dialog) stays.
  const runAfterClose = () => {
    const run = afterClose;
    afterClose = undefined;
    const active = document.activeElement;
    const dialog = document
      .querySelector(
        `[data-suggestion-dialog="${CSS.escape(props.entry.suggestion.id)}"]`
      )
      ?.closest('[role="dialog"]');
    if (!active || active === document.body || dialog?.contains(active)) {
      (
        row?.querySelector<HTMLElement>('[data-suggestion-details]') ??
        row?.querySelector<HTMLElement>('[data-suggestion-press]')
      )?.focus({ preventScroll: true });
    }
    run?.();
  };
  const actions = () => rowActions(props, () => handoff.pressed());
  const waiting = () => waits(props.entry);
  const agent = () => hasAgentLine(props.entry);
  const expanded = () => waiting() && props.expanded;
  // A done or finished row opens its dialog too, with Open as its one action.
  const settledDialog = () =>
    props.entry.state === 'done' || props.entry.state === 'finished';
  // Mounted for every waiting row, though only its agent line opens it: work
  // that leaves while it is open (a draft sent elsewhere) keeps it open.
  const opensDialog = () => waiting() || settledDialog();
  const dialogActions = () =>
    closingFirst(
      settledDialog()
        ? {
            primary: { label: t('suggestions.openItem'), run: props.onOpen },
            more: [],
          }
        : actions(),
      (action) => closeThen(() => action.run())
    );
  const titleId = () => `suggestion-title-${props.entry.suggestion.id}`;
  const settled = () =>
    props.entry.state === 'markedDone' ||
    props.entry.state === 'done' ||
    props.entry.state === 'dismissed';
  const press = (): (() => void) | undefined => {
    if (waiting()) return () => props.onExpandedChange(!props.expanded);
    if (settledDialog()) return () => setDialogOpen(true);

    return settledPress(props);
  };
  // The row's head presses as its title does. Its own controls, anything
  // portaled from it (its menu, its dialog), what it opened to (text to
  // select, pills) and its agent line keep their clicks.
  const pressRow = (event: MouseEvent) => {
    const target = event.target;
    if (!(target instanceof Element) || !row?.contains(target)) return;
    if (!target.closest('[data-suggestion-head]')) return;
    if (
      target.closest(
        'button, a, input, [role="switch"], [data-suggestion-body]'
      )
    ) {
      return;
    }
    press()?.();
  };
  // A failed action or a rewrite says so on the row's line, open or not.
  const noted = () => props.entry.failed || props.entry.changed;
  const title = () => (
    <Cut>
      <Item.Title
        id={titleId()}
        class={cn(
          'truncate text-ink',
          props.entry.state === 'markedDone' && 'text-ink-muted line-through',
          props.entry.state === 'done' && 'text-ink-muted',
          props.entry.state === 'dismissed' &&
            'text-ink-disabled group-has-focus-visible/suggestion:text-ink-subtle not-touch:group-hover/suggestion:text-ink-subtle'
        )}
      >
        {props.entry.state === 'routineOn'
          ? t(
              props.routineEnabled === false
                ? 'suggestions.routineIsOff'
                : 'suggestions.routineIsOn',
              { title: props.entry.suggestion.title }
            )
          : props.entry.suggestion.title}
      </Item.Title>
    </Cut>
  );

  return (
    <FocusHandoffContext.Provider value={handoff}>
      <div
        ref={row}
        role="article"
        aria-labelledby={titleId()}
        data-suggestion={props.entry.suggestion.id}
        data-suggestion-state={props.entry.state}
        data-suggestion-settled={settled() ? '' : undefined}
        data-suggestion-expanded={expanded() ? '' : undefined}
        class="group/suggestion flex flex-col text-sm text-ink"
        onClick={pressRow}
      >
        {/* The card sits a surface above the panel and over the top of its agent line. */}
        <Layer depth={2}>
          <div
            class={cn(
              'relative z-1 overflow-hidden rounded-[20px] border',
              // A row that no longer waits steps back into the panel.
              waiting() ? 'border-edge bg-surface' : 'border-edge-muted'
            )}
            data-suggestion-card
          >
            <div
              class="flex min-h-15 min-w-0 items-start gap-3 py-2.5 pr-2.5 pl-3.5 group-has-focus-visible/suggestion:bg-hover not-touch:group-hover/suggestion:bg-hover"
              data-suggestion-head
            >
              <span class="flex h-10 shrink-0 items-center">
                <RowCheck
                  entry={props.entry}
                  onMarkDone={() => {
                    handoff.pressed();
                    props.onMarkDone(props.entry.suggestion);
                  }}
                  onDismiss={() => {
                    handoff.pressed();
                    props.onDismiss();
                  }}
                />
              </span>
              <Item.Content class="gap-0.5">
                <Show
                  when={press()}
                  fallback={
                    <div class="flex min-w-0 flex-col gap-0.5">{title()}</div>
                  }
                >
                  {(pressed) => (
                    <button
                      type="button"
                      class="flex min-w-0 flex-col gap-0.5 rounded-sm text-left outline-none focus-visible:ring-2 focus-visible:ring-edge-focus"
                      aria-haspopup={settledDialog() ? 'dialog' : undefined}
                      aria-expanded={waiting() ? expanded() : undefined}
                      onClick={() => pressed()()}
                      data-suggestion-press
                    >
                      {title()}
                    </button>
                  )}
                </Show>
                <Show when={!expanded() || noted()}>
                  <StateLine {...props} />
                </Show>
                <CollapseTransition open={expanded()}>
                  <div
                    class="flex min-w-0 flex-col gap-2.5 pb-1.5"
                    data-suggestion-body
                  >
                    <p
                      class="text-[13px] leading-[18px] wrap-break-word text-ink-muted"
                      data-suggestion-summary
                    >
                      {routineSentence(props.entry.suggestion) ??
                        props.entry.suggestion.summary}
                    </p>
                    <AboutPills
                      about={props.entry.suggestion.about}
                      parts={props.parts}
                      onOpen={props.onOpenAbout}
                    />
                  </div>
                </CollapseTransition>
              </Item.Content>
              <StateEnd {...props} actions={actions} />
            </div>
          </div>
        </Layer>
        <Show when={agent()}>
          <AgentLine
            entry={props.entry}
            primary={actions().primary}
            onDetails={() => setDialogOpen(true)}
          />
        </Show>
      </div>
      <Show when={opensDialog()}>
        <SuggestionDialog
          open={dialogOpen()}
          onOpenChange={setDialogOpen}
          onClosed={runAfterClose}
          entry={props.entry}
          parts={props.parts}
          primary={dialogActions().primary}
          more={dialogActions().more}
          onOpenAbout={(target) => closeThen(() => props.onOpenAbout(target))}
        />
      </Show>
    </FocusHandoffContext.Provider>
  );
}
