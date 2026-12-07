import { formatLocale, t } from '@app/lib/i18n';
import { onElementConnect } from '@core/util/onElementConnect';
import PaperPlaneIcon from '@icon/system/regular/paper-plane-tilt.svg';
import WarningCircleIcon from '@icon/system/regular/warning-circle.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, cn, Item, Layer, Spinner, ToggleSwitch } from '@ui';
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
import { Cut } from './cut';
import { RowTile } from './row-tile';
import { SuggestionDialog } from './suggestion-dialog';
import { type RowAction, SuggestionMenu } from './suggestion-menu';
import { ageLabel } from './waiting';

export type SuggestionRowProps = {
  entry: FeedEntry;
  parts: SuggestionItemParts;
  /** Whether a turned-on row's saved routine is on; undefined while unknown. */
  routineEnabled?: boolean;
  /**
   * Whether its dialog is open. The view holds it, so a row made anew when a
   * feed read moves it to another section keeps it.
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
  /** Open one of the items it is about, from the row or its dialog. */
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

/**
 * The line under the title for a settled row's state, and for a waiting
 * row's note: an action that failed, or text rewritten under it.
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

/** Asked to stop and not yet stopped. */
function stopping(suggestion: Suggestion): boolean {
  return (
    suggestion.kind === 'prompt' &&
    suggestion.runMode === 'background' &&
    !!suggestion.run?.stopping
  );
}

/**
 * A waiting or running row's main action, the rest in groups, and the one
 * of them that puts it aside, which the row also offers on its own cross
 * where one press of it can be undone: not for a routine idea, which leaves
 * for good, nor for a run, which it would stop.
 */
type RowActions = {
  primary: RowAction;
  more: RowAction[][];
  cross?: RowAction;
};

/**
 * The same actions, each closing the dialog it is pressed in first: `close`
 * closes it and runs the action once the dialog has handed focus back.
 */
function closingFirst(
  actions: Pick<RowActions, 'primary' | 'more'>,
  close: (action: RowAction) => void
): Pick<RowActions, 'primary' | 'more'> {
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
    cross:
      running || suggestion.kind === 'routine'
        ? undefined
        : { ...dismiss, disabled: entry.busy },
  };
}

/** What pressing a settled row's text does, if anything. */
function settledPress(props: SuggestionRowProps): (() => void) | undefined {
  return props.entry.state === 'dismissed' ? undefined : props.onOpen;
}

/** The row's controls, at its right and level with its title. */
function RowEnd(props: { children?: JSX.Element }) {
  return (
    <Item.Actions
      class="ml-2 h-10 justify-end gap-2 self-start"
      data-suggestion-end
    >
      {props.children}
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
  // Starting a run is the one action that does work; the rest open something.
  const runs = () => {
    const shown = suggestion();

    return (
      shown.kind === 'prompt' &&
      shown.runMode === 'background' &&
      props.entry.state !== 'running'
    );
  };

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
        <RowEnd>
          <Show
            when={
              suggestion().kind === 'entity' && props.entry.state === 'open'
                ? ageLabel(suggestion())
                : undefined
            }
          >
            {(age) => (
              // The first thing a narrow pane gives up.
              <span
                class="hidden text-xs leading-4 font-medium whitespace-nowrap text-ink-disabled @[560px]:inline"
                data-suggestion-time
              >
                {age()}
              </span>
            )}
          </Show>
          {/* The row's one action: take it up, or stop its run. */}
          <Button
            variant={runs() ? 'primary' : 'secondary'}
            size="sm"
            loading={props.actions().primary.busy}
            disabled={props.actions().primary.disabled}
            onClick={() => props.actions().primary.run()}
            data-suggestion-action
          >
            {props.actions().primary.label}
          </Button>
          <SuggestionMenu
            title={suggestion().title}
            groups={props.actions().more}
            size="icon-sm"
          />
          <Show when={props.actions().cross}>
            {(cross) => (
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label={cross().label}
                tooltip={cross().label}
                disabled={cross().disabled}
                onClick={() => cross().run()}
                data-suggestion-dismiss
              >
                <XIcon class="size-4" aria-hidden="true" />
              </Button>
            )}
          </Show>
        </RowEnd>
      </Match>
    </Switch>
  );
}

/**
 * What a row that waits or runs says under its title: its summary over a few
 * lines, what a run would post or send, whole, how its run stands, and the
 * items it is about as pills, each of which opens.
 */
function WaitingBody(props: SuggestionRowProps) {
  const suggestion = () => props.entry.suggestion;
  const sends = () => {
    const shown = suggestion();

    return shown.kind === 'prompt' && shown.runMode === 'background'
      ? shown.sends
      : undefined;
  };
  const drafted = () => {
    const shown = suggestion();

    return shown.kind === 'entity' && !!shown.draft;
  };

  return (
    <div class="flex min-w-0 flex-col gap-1.5" data-suggestion-body>
      <p
        class="line-clamp-3 text-[13px] leading-[18px] wrap-break-word text-ink-muted"
        data-suggestion-summary
      >
        {routineSentence(suggestion()) ?? suggestion().summary}
      </p>
      {/* Never cut: Run is the approval, so it is read first. */}
      <Show when={sends()}>
        {(sends) => (
          <p
            class="flex min-w-0 items-start gap-1.5 text-[13px] leading-[18px] text-ink"
            data-suggestion-sends
          >
            <PaperPlaneIcon
              class="mt-px size-4 shrink-0 text-ink-muted"
              aria-hidden="true"
            />
            <span class="min-w-0 wrap-break-word">{sends()}</span>
          </p>
        )}
      </Show>
      <Switch>
        <Match when={props.entry.state === 'running'}>
          <RowLine tone="muted">
            <Spinner size="sm" decorative class="size-4" />
            <span role="status" class="truncate" data-suggestion-run>
              {stopping(suggestion())
                ? t('suggestions.stoppingNow')
                : t('suggestions.runningNow')}
            </span>
          </RowLine>
        </Match>
        <Match when={props.entry.state === 'failed'}>
          <RowLine tone="failure">
            <WarningCircleIcon class="size-4 shrink-0" aria-hidden="true" />
            <span class="truncate" data-suggestion-run>
              {t('suggestions.runFailed')}
            </span>
          </RowLine>
        </Match>
        <Match when={drafted()}>
          <RowLine tone="muted">
            <span class="truncate" data-suggestion-drafted>
              {t('suggestions.replyDrafted')}
            </span>
          </RowLine>
        </Match>
      </Switch>
      <AboutPills
        about={suggestion().about}
        from={entityFrom(suggestion())}
        parts={props.parts}
        onOpen={props.onOpenAbout}
      />
    </div>
  );
}

/** Who wrote the item a to-do is about. */
function entityFrom(suggestion: Suggestion): string | undefined {
  return suggestion.kind === 'entity' ? suggestion.from : undefined;
}

/**
 * One suggestion as a row: a card with a tile in its colour, its title, and
 * its controls. A row that waits or runs has one state: its summary over a
 * few lines, what a run would send in full (Run, on the row, is the
 * approval), how a run stands, and the items it is about as pills; at its
 * right, its one action, a "…" menu for the rest, and a cross that
 * dismisses it where Undo can bring it back. Pressing the row opens its dialog, with the whole prompt or
 * draft. Pressing a finished row opens its dialog too, and any other settled
 * row what it left.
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
  // The dialog has no trigger for Kobalte to hand focus back to, so the row's
  // title takes it before the action runs and moves it on. Focus the person
  // already moved out of this dialog (another row, another dialog) stays.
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
      row
        ?.querySelector<HTMLElement>('[data-suggestion-press]')
        ?.focus({ preventScroll: true });
    }
    run?.();
  };
  const actions = () => rowActions(props, () => handoff.pressed());
  const waiting = () => waits(props.entry);
  // A done or finished row opens its dialog too, with Open as its one action.
  const settledDialog = () =>
    props.entry.state === 'done' || props.entry.state === 'finished';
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
  const press = (): (() => void) | undefined =>
    opensDialog() ? () => setDialogOpen(true) : settledPress(props);
  // The row presses as its title does. Its own controls, its pills and the
  // line they scroll in, and anything portaled from it (its menu, its dialog)
  // keep their clicks, and a drag that selected its text is not a press.
  const pressRow = (event: MouseEvent) => {
    const target = event.target;
    if (!(target instanceof Element) || !row?.contains(target)) return;
    if (
      target.closest(
        'button, a, input, [role="switch"], [data-suggestion-about]'
      )
    ) {
      return;
    }
    if (window.getSelection()?.isCollapsed === false) return;
    press()?.();
  };
  // A failed action or a rewrite says so on a line of the row.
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
        class="group/suggestion flex flex-col text-sm text-ink"
        onClick={pressRow}
      >
        {/* The card sits a surface above the panel. */}
        <Layer depth={2}>
          <div
            class={cn(
              '@container overflow-hidden rounded-[20px] border',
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
                <RowTile entry={props.entry} />
              </span>
              <Item.Content class="gap-1 py-0.5">
                <Show
                  when={press()}
                  fallback={
                    <div class="flex min-w-0 flex-col gap-0.5">{title()}</div>
                  }
                >
                  {(pressed) => (
                    <button
                      type="button"
                      class="flex max-w-full min-w-0 flex-col gap-0.5 self-start rounded-sm text-left outline-none focus-visible:ring-2 focus-visible:ring-edge-focus"
                      aria-haspopup={opensDialog() ? 'dialog' : undefined}
                      onClick={() => pressed()()}
                      data-suggestion-press
                    >
                      {title()}
                    </button>
                  )}
                </Show>
                <Show when={!waiting() || noted()}>
                  <StateLine {...props} />
                </Show>
                <Show when={waiting()}>
                  <WaitingBody {...props} />
                </Show>
              </Item.Content>
              <StateEnd {...props} actions={actions} />
            </div>
          </div>
        </Layer>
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
