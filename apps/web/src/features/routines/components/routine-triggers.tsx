import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { isMobile } from '@core/mobile/isMobile';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretLeftIcon from '@icon/system/regular/caret-left.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Popover } from '@kobalte/core/popover';
import {
  Button,
  type ButtonSize,
  type ButtonVariant,
  badgeTriggerClasses,
  cn,
  Tooltip,
} from '@ui';
import {
  type Accessor,
  createSignal,
  For,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import {
  describeTrigger,
  type EventTriggerDraft,
  eventScopeKind,
  eventTriggerDescription,
  eventTriggerLabel,
  isGlobalEvent,
  type PayloadTestDraft,
  type RoutineEventGroup,
  type RoutineTriggerDraft,
  routineEvents,
  validateTriggers,
} from '../core/routine-triggers';
import { RoutineScheduleSettings } from './routine-schedule-settings';
import { menuMount } from './routine-search-menu';
import { addableFilters, TriggerFilters } from './routine-trigger-filters';
import { TRIGGER_GROUP_ICONS } from './routine-trigger-icons';
import { TriggerMenu } from './routine-trigger-menu';
import type { EventSlots } from './routine-trigger-slots';

function triggerGroup(trigger: EventTriggerDraft): RoutineEventGroup {
  return match(eventScopeKind(trigger))
    .returnType<RoutineEventGroup>()
    .with('TASK', () => 'Tasks')
    .with('THREAD', () => 'Email')
    .with('DOCUMENT', () => 'Documents')
    .with('CALL_RECORD', () => 'Calls')
    .with('CHANNEL', () => 'Channels')
    .with('GITHUB', () => 'GitHub')
    .exhaustive();
}

function TriggerIcon(props: { trigger: RoutineTriggerDraft; class: string }) {
  const icon = () =>
    props.trigger.kind === 'event'
      ? TRIGGER_GROUP_ICONS[triggerGroup(props.trigger)]
      : props.trigger.frequency === 'once'
        ? CalendarIcon
        : TRIGGER_GROUP_ICONS.Schedule;
  return <Dynamic component={icon()} class={props.class} />;
}

/** A trigger's one-line summary; the line shows whole as a tooltip only while it is cut off. */
function EventLabelSlot(props: { children: JSX.Element; class?: string }) {
  let slot!: HTMLSpanElement;
  const [text, setText] = createSignal('');
  return (
    <Tooltip.Root
      measureTarget={() => slot}
      onOpenChange={(open) => {
        if (open) setText(slot.textContent ?? '');
      }}
    >
      <Tooltip.Trigger
        as="span"
        ref={slot}
        class={cn('min-w-0 truncate', props.class)}
      >
        {props.children}
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content>{text()}</Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

/** Whether an event trigger watches particular items, read as "in …". */
function hasScope(trigger: EventTriggerDraft) {
  return !isGlobalEvent(trigger.events) || trigger.ids !== undefined;
}

function scopeFieldLabel(trigger: EventTriggerDraft) {
  return match(eventScopeKind(trigger))
    .with('THREAD', () => 'Inbox')
    .with('TASK', () => 'Which tasks')
    .with('DOCUMENT', () => 'Which documents')
    .with('CHANNEL', () => 'Which channels')
    .with('CALL_RECORD', () => 'Which calls')
    .with('GITHUB', () => 'Repositories')
    .exhaustive();
}

/** A new event trigger's settings: what it watches, then its AI check. */
function EventSettings(
  props: EventSlots & {
    trigger: EventTriggerDraft;
    onChange: (trigger: EventTriggerDraft) => void;
  }
) {
  const [choosing, setChoosing] = createSignal(false);
  const trigger = () => props.trigger;
  return (
    <div class="grid gap-3">
      <p class="text-xs leading-4 text-ink-muted">
        {eventTriggerDescription(props.trigger)}
      </p>
      {props.renderEventSettings?.(trigger, (patch) =>
        props.onChange({ ...props.trigger, ...patch })
      )}
      <Show when={hasScope(props.trigger)}>
        <div class="grid gap-1.5">
          <span class="text-xs font-medium text-ink-muted">
            {scopeFieldLabel(props.trigger)}
          </span>
          <button
            type="button"
            aria-expanded={choosing()}
            class={badgeTriggerClasses({
              variant: 'secondary',
              size: 'sm',
              class: 'w-fit max-w-full',
            })}
            onClick={() => setChoosing(!choosing())}
          >
            <EventLabelSlot>{props.renderEventLabel(trigger)}</EventLabelSlot>
            <CaretDownIcon
              class={cn(
                'size-3 shrink-0 transition-transform',
                choosing() && 'rotate-180'
              )}
            />
          </button>
          <Show when={choosing()}>
            <div class="max-h-60 overflow-y-auto rounded-lg border border-edge-muted">
              {props.renderEventScope(trigger, (ids) =>
                props.onChange({ ...props.trigger, ids })
              )}
            </div>
          </Show>
        </div>
      </Show>
      {props.renderEventCondition?.(trigger, (condition) =>
        props.onChange({ ...props.trigger, condition })
      )}
    </div>
  );
}

/** The panel's contents, created fresh each time it opens. */
function PanelBody(
  props: EventSlots & {
    trigger: RoutineTriggerDraft;
    isNew: boolean;
    onSave: (trigger: RoutineTriggerDraft) => void;
    onClose: () => void;
    onRemove?: () => void;
    onBack?: () => void;
  }
) {
  const [pending, setPending] = createSignal(props.trigger);
  const [error, setError] = createSignal<string | null>(null);
  const edit = (trigger: RoutineTriggerDraft) => {
    setPending(trigger);
    setError(null);
  };
  const schedule = () => {
    const value = pending();
    return value.kind === 'schedule' ? value : undefined;
  };
  const event = () => {
    const value = pending();
    return value.kind === 'event' ? value : undefined;
  };
  const title = () => {
    const value = event();
    if (value) return eventTriggerLabel(value);
    return schedule()?.frequency === 'once' ? 'Once' : 'On a schedule';
  };
  const save = () => {
    const value = pending();
    const message = validateTriggers(
      [value],
      props.isNew || value.kind === 'event'
    );
    if (message) {
      setError(message);
      return;
    }
    props.onSave(value);
  };
  return (
    <>
      <div class="flex shrink-0 items-center gap-1.5 px-3.5 pt-3">
        <Show when={props.onBack}>
          {(back) => (
            <Button
              variant="ghost"
              size="icon-xs"
              class="-ml-1"
              aria-label="Back to triggers"
              onClick={() => back()()}
            >
              <CaretLeftIcon class="size-3.5" />
            </Button>
          )}
        </Show>
        <span class="min-w-0 truncate text-sm font-semibold">{title()}</span>
      </div>
      <div class="min-h-0 overflow-y-auto overscroll-contain px-3.5 pb-3.5 pt-3">
        <Show when={schedule()}>
          {(value) => (
            <RoutineScheduleSettings
              trigger={value()}
              onChange={(patch) => edit({ ...value(), ...patch })}
            />
          )}
        </Show>
        <Show when={event()}>
          {(value) => (
            <EventSettings
              trigger={value()}
              onChange={edit}
              renderEventLabel={props.renderEventLabel}
              renderEventScope={props.renderEventScope}
              renderEventCondition={props.renderEventCondition}
              renderEventSettings={props.renderEventSettings}
              renderEventGroup={props.renderEventGroup}
            />
          )}
        </Show>
        <Show when={error()}>
          {(message) => (
            <p role="alert" class="mt-3 text-xs text-failure">
              {message()}
            </p>
          )}
        </Show>
      </div>
      <div class="flex shrink-0 items-center gap-1.5 border-t border-edge-muted px-3.5 py-2.5">
        <Show when={props.onRemove}>
          {(remove) => (
            <Button
              variant="danger-ghost"
              size="sm"
              onClick={() => {
                props.onClose();
                remove()();
              }}
            >
              Remove trigger
            </Button>
          )}
        </Show>
        <span class="flex-1" />
        <Button variant="ghost" size="sm" onClick={() => props.onClose()}>
          Cancel
        </Button>
        <Button variant="primary" size="sm" onClick={save}>
          {props.isNew ? 'Add trigger' : 'Done'}
        </Button>
      </div>
    </>
  );
}

/**
 * One trigger's settings panel. With `anchor` it renders the element that
 * opens it; otherwise it opens beside `anchorRef`, e.g. after a menu choice.
 */
function TriggerPanel(
  props: EventSlots & {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    trigger: RoutineTriggerDraft;
    isNew: boolean;
    onSave: (trigger: RoutineTriggerDraft) => void;
    onRemove?: () => void;
    onBack?: () => void;
    anchor?: {
      label: string;
      title?: string;
      class: string;
      content: JSX.Element;
    };
    anchorRef?: Accessor<HTMLElement | undefined>;
  }
) {
  let triggerRef: HTMLButtonElement | undefined;
  const anchor = () => props.anchorRef?.() ?? triggerRef;
  const title = () => (props.isNew ? 'Add trigger' : 'Edit trigger');
  const body = () => (
    <PanelBody
      trigger={props.trigger}
      isNew={props.isNew}
      renderEventLabel={props.renderEventLabel}
      renderEventScope={props.renderEventScope}
      renderEventCondition={props.renderEventCondition}
      renderEventSettings={props.renderEventSettings}
      renderEventGroup={props.renderEventGroup}
      onSave={(value) => {
        props.onSave(value);
        props.onOpenChange(false);
      }}
      onClose={() => props.onOpenChange(false)}
      onRemove={props.onRemove}
      onBack={props.onBack}
    />
  );
  return (
    <Show
      when={isMobile()}
      fallback={
        <Popover
          open={props.open}
          onOpenChange={props.onOpenChange}
          anchorRef={props.anchorRef}
          placement="bottom-start"
          gutter={6}
          boundary={() => document.documentElement}
        >
          <Show when={props.anchor}>
            {(value) => (
              <Popover.Trigger
                ref={triggerRef}
                aria-label={value().label}
                title={value().title}
                class={value().class}
              >
                {value().content}
              </Popover.Trigger>
            )}
          </Show>
          <Popover.Portal
            // Inside a dialog (template activation), stay in its focus scope.
            mount={menuMount(anchor())}
            ref={(element) => {
              element.style.display = 'contents';
            }}
          >
            <Popover.Content
              class="menu-surface z-modal flex max-h-[min(36rem,var(--kb-popper-content-available-height))] w-[22rem] max-w-[calc(100vw-1rem)] flex-col overflow-hidden"
              onKeyDown={(e) => e.stopPropagation()}
            >
              <Popover.Title class="sr-only">{title()}</Popover.Title>
              {body()}
            </Popover.Content>
          </Popover.Portal>
        </Popover>
      }
    >
      {/* A phone edits the trigger in a sheet, not a panel by the token. */}
      <Show when={props.anchor}>
        {(value) => (
          <button
            ref={triggerRef}
            type="button"
            aria-label={value().label}
            aria-haspopup="dialog"
            aria-expanded={props.open}
            class={value().class}
            onClick={() => props.onOpenChange(true)}
          >
            {value().content}
          </button>
        )}
      </Show>
      <MobileDrawer
        side="bottom"
        open={props.open}
        onOpenChange={props.onOpenChange}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content aria-label={title()} class="flex flex-col">
            <MobileDrawer.Handle class="pb-1" />
            {body()}
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
    </Show>
  );
}

/** "+ Add trigger": the nested menu, then the chosen trigger's panel. */
function AddTrigger(
  props: EventSlots & {
    onAdd: (trigger: RoutineTriggerDraft) => void;
    label: string;
    variant: ButtonVariant;
    size: ButtonSize;
  }
) {
  let button: HTMLButtonElement | undefined;
  const [menuOpen, setMenuOpen] = createSignal(false);
  const [pending, setPending] = createSignal<RoutineTriggerDraft>();
  return (
    <>
      <TriggerMenu
        open={menuOpen()}
        onOpenChange={setMenuOpen}
        onSelect={setPending}
        renderGroup={props.renderEventGroup}
        offerEvents={props.offerEvents}
        hiddenEvents={props.hiddenEvents}
        triggerLabel="Add trigger"
        triggerVariant={props.variant}
        triggerSize={props.size}
        ref={(element) => {
          button = element;
        }}
      >
        <PlusIcon class="size-3.5 shrink-0" />
        {props.label}
      </TriggerMenu>
      <Show when={pending()} keyed>
        {(trigger) => (
          <TriggerPanel
            open
            onOpenChange={(open) => {
              if (!open) setPending(undefined);
            }}
            trigger={trigger}
            isNew
            anchorRef={() => button}
            renderEventLabel={props.renderEventLabel}
            renderEventScope={props.renderEventScope}
            renderEventCondition={props.renderEventCondition}
            renderEventSettings={props.renderEventSettings}
            renderEventGroup={props.renderEventGroup}
            onSave={props.onAdd}
            onBack={() => {
              setPending(undefined);
              setMenuOpen(true);
            }}
          />
        )}
      </Show>
    </>
  );
}

/** Keep what still applies when an event trigger switches to another event. */
function switchEvent(
  current: EventTriggerDraft,
  next: EventTriggerDraft
): EventTriggerDraft {
  // Choosing the event it already has changes nothing.
  if (eventTriggerLabel(next) === eventTriggerLabel(current)) return current;
  const sameItems = eventScopeKind(current) === eventScopeKind(next);
  const labeled = (trigger: EventTriggerDraft) =>
    trigger.events.includes('email.labeled');
  return {
    ...current,
    events: next.events,
    ids: sameItems ? current.ids : next.ids,
    inboxes: sameItems ? current.inboxes : undefined,
    labels: labeled(current) && labeled(next) ? current.labels : undefined,
    ...switchGithub(current, next),
  };
}

const sameTest = (left: PayloadTestDraft, right: PayloadTestDraft) =>
  left.path === right.path &&
  left.op === right.op &&
  left.value === right.value;

/**
 * Moving between GitHub choices takes the new choice's events, actions and
 * payload tests, but keeps what the person narrowed it to: repositories, bots,
 * and the tests they added on top of the old choice.
 */
function switchGithub(
  current: EventTriggerDraft,
  next: EventTriggerDraft
): Pick<EventTriggerDraft, 'github' | 'match'> {
  if (!current.github || !next.github)
    return { github: next.github, match: next.match };
  const preset = routineEvents.find(
    (item) =>
      item.value === 'github' && item.label === eventTriggerLabel(current)
  )?.preset;
  const added = (current.match ?? []).filter(
    (test) => !preset?.match?.some((own) => sameTest(own, test))
  );
  const nextTests = next.match ?? [];
  const kept = added.filter(
    (test) => !nextTests.some((own) => own.path === test.path)
  );
  const match = [...nextTests, ...kept];
  return {
    github: {
      ...next.github,
      repositories: current.github.repositories,
      includeBots: current.github.includeBots,
    },
    // Set even when empty: the old choice's own tests must not carry over.
    match: match.length ? match : undefined,
  };
}

/** The sentence's first token: the event, opening the menu to change it. */
function EventToken(
  props: EventSlots & {
    trigger: EventTriggerDraft;
    onSave: (trigger: RoutineTriggerDraft) => void;
    onRemove: () => void;
  }
) {
  let button: HTMLButtonElement | undefined;
  const [menuOpen, setMenuOpen] = createSignal(false);
  // Switching to a schedule needs its settings first.
  const [schedule, setSchedule] = createSignal<RoutineTriggerDraft>();
  return (
    <>
      <TriggerMenu
        open={menuOpen()}
        onOpenChange={setMenuOpen}
        current={eventTriggerLabel(props.trigger)}
        renderGroup={props.renderEventGroup}
        offerEvents={props.offerEvents}
        hiddenEvents={props.hiddenEvents}
        onSelect={(value) => {
          if (value.kind !== 'event') {
            setSchedule({ ...value, id: props.trigger.id });
            return;
          }
          const next = switchEvent(props.trigger, value);
          if (next !== props.trigger) props.onSave(next);
        }}
        onRemove={props.onRemove}
        triggerLabel={`Change ${eventTriggerLabel(props.trigger)} trigger`}
        triggerTitle={eventTriggerLabel(props.trigger)}
        triggerVariant="secondary"
        triggerSize="md"
        triggerClass="min-w-0 max-w-full"
        ref={(element) => {
          button = element;
        }}
      >
        <TriggerIcon trigger={props.trigger} class="size-4 shrink-0" />
        <span class="min-w-0 truncate">{eventTriggerLabel(props.trigger)}</span>
        <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
      </TriggerMenu>
      <Show when={schedule()} keyed>
        {(value) => (
          <TriggerPanel
            open
            onOpenChange={(open) => {
              if (!open) setSchedule(undefined);
            }}
            trigger={value}
            isNew={false}
            anchorRef={() => button}
            renderEventLabel={props.renderEventLabel}
            renderEventScope={props.renderEventScope}
            renderEventCondition={props.renderEventCondition}
            renderEventSettings={props.renderEventSettings}
            renderEventGroup={props.renderEventGroup}
            onSave={props.onSave}
          />
        )}
      </Show>
    </>
  );
}

/** "in Your inbox": what the event watches, picked in place. */
function ScopeToken(
  props: EventSlots & {
    trigger: EventTriggerDraft;
    onSave: (trigger: RoutineTriggerDraft) => void;
    /** Its items must be picked before the routine can be created. */
    missing?: boolean;
  }
) {
  let triggerRef: HTMLButtonElement | undefined;
  const trigger = () => props.trigger;
  return (
    <Popover placement="bottom-start" gutter={6}>
      <Popover.Trigger
        ref={triggerRef}
        aria-label={`${scopeFieldLabel(props.trigger)} for ${eventTriggerLabel(props.trigger)}`}
        class={badgeTriggerClasses({
          variant: 'ghost',
          size: 'md',
          class: cn(
            'min-w-0 max-w-full',
            props.missing && 'text-failure ring-1 ring-failure'
          ),
        })}
      >
        <EventLabelSlot>{props.renderEventLabel(trigger)}</EventLabelSlot>
        <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
      </Popover.Trigger>
      <Popover.Portal mount={menuMount(triggerRef)}>
        <Popover.Content class="menu-surface z-modal max-h-80 w-80 max-w-[calc(100vw-1rem)] overflow-y-auto">
          <Popover.Title class="sr-only">
            {scopeFieldLabel(props.trigger)}
          </Popover.Title>
          {props.renderEventScope(trigger, (ids) =>
            props.onSave({ ...props.trigger, ids })
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

/**
 * "in All repositories" or "with Any label": a trigger's own settings in its
 * panel, a GitHub trigger's selector and payload tests or the labels an email
 * label trigger watches.
 */
function SettingsToken(
  props: EventSlots & {
    trigger: EventTriggerDraft;
    onSave: (trigger: RoutineTriggerDraft) => void;
    onRemove: () => void;
  }
) {
  const [open, setOpen] = createSignal(false);
  const trigger = () => props.trigger;
  return (
    <TriggerPanel
      {...props}
      open={open()}
      onOpenChange={setOpen}
      isNew={false}
      anchor={{
        label: `${scopeFieldLabel(props.trigger)} for ${eventTriggerLabel(props.trigger)}`,
        class: badgeTriggerClasses({
          variant: 'ghost',
          size: 'md',
          class: 'min-w-0 max-w-full',
        }),
        content: (
          <>
            <EventLabelSlot>{props.renderEventLabel(trigger)}</EventLabelSlot>
            <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
          </>
        ),
      }}
    />
  );
}

/** One trigger as a sentence of tokens, its filters hanging below. */
function TriggerSentence(
  props: EventSlots & {
    trigger: RoutineTriggerDraft;
    /** A value it needs is missing: its time, or the items it watches. */
    missing?: boolean;
    onSave: (trigger: RoutineTriggerDraft) => void;
    onRemove: () => void;
  }
) {
  const [open, setOpen] = createSignal(false);
  const event = () =>
    props.trigger.kind === 'event' ? props.trigger : undefined;
  const schedule = () =>
    props.trigger.kind === 'schedule' ? props.trigger : undefined;
  /** An event trigger with a filter, or one that can take one. */
  const filtered = () => {
    const value = event();
    return value &&
      (value.condition?.trim() ||
        value.inboxes?.length ||
        addableFilters(props, value).length)
      ? value
      : undefined;
  };
  return (
    <div
      class="flex min-w-0 flex-col gap-2.5 rounded-lg"
      data-missing-field={props.missing ? props.trigger.id : undefined}
    >
      <div class="flex min-w-0 flex-wrap items-center gap-2">
        <Show when={schedule()}>
          {(value) => (
            <TriggerPanel
              {...props}
              trigger={value()}
              open={open()}
              onOpenChange={setOpen}
              isNew={false}
              anchor={{
                label: `Edit ${describeTrigger(value())} trigger`,
                title: `${describeTrigger(value())} · ${value().timezone.replace(/_/g, ' ')}`,
                class: badgeTriggerClasses({
                  variant: 'secondary',
                  size: 'md',
                  class: cn(
                    'min-w-0 max-w-full',
                    props.missing && 'text-failure ring-1 ring-failure'
                  ),
                }),
                content: (
                  <>
                    <TriggerIcon trigger={value()} class="size-4 shrink-0" />
                    <span class="min-w-0 truncate">
                      {describeTrigger(value())}
                    </span>
                    <CaretDownIcon class="size-3 shrink-0 text-ink-muted" />
                  </>
                ),
              }}
            />
          )}
        </Show>
        <Show when={event()}>
          {(value) => (
            <>
              <EventToken {...props} trigger={value()} />
              <Show
                when={hasScope(value())}
                fallback={
                  <Switch>
                    {/* The labels an email label trigger watches, picked in its panel. */}
                    <Match when={value().events.includes('email.labeled')}>
                      <span class="flex min-w-0 max-w-full items-center gap-2">
                        <span class="text-sm text-ink-muted">with</span>
                        <SettingsToken {...props} trigger={value()} />
                      </span>
                    </Match>
                    {/* Email watches the owner's inboxes; an inbox filter narrows them. */}
                    <Match when={eventScopeKind(value()) === 'THREAD'}>
                      <span class="flex min-w-0 max-w-full items-center gap-2">
                        <span class="text-sm text-ink-muted">in</span>
                        <EventLabelSlot class="px-1 text-sm font-medium text-ink">
                          {props.renderEventLabel(value)}
                        </EventLabelSlot>
                      </span>
                    </Match>
                    <Match when={eventScopeKind(value()) === 'GITHUB'}>
                      <span class="flex min-w-0 max-w-full items-center gap-2">
                        <span class="text-sm text-ink-muted">in</span>
                        <SettingsToken {...props} trigger={value()} />
                      </span>
                    </Match>
                  </Switch>
                }
              >
                {/* "in" wraps with its scope, never alone at a line's end. */}
                <span class="flex min-w-0 max-w-full items-center gap-2">
                  <span class="text-sm text-ink-muted">in</span>
                  <ScopeToken
                    {...props}
                    trigger={value()}
                    missing={props.missing}
                  />
                </span>
                <Show when={value().events.includes('email.labeled')}>
                  <span class="flex min-w-0 max-w-full items-center gap-2">
                    <span class="text-sm text-ink-muted">with</span>
                    <SettingsToken {...props} trigger={value()} />
                  </span>
                </Show>
              </Show>
            </>
          )}
        </Show>
      </div>
      <Show when={filtered()}>
        {(value) => <TriggerFilters {...props} trigger={value()} />}
      </Show>
    </div>
  );
}

export function RoutineTriggers(
  props: EventSlots & {
    triggers: RoutineTriggerDraft[];
    onChange: (triggers: RoutineTriggerDraft[]) => void;
    /**
     * `rows` (default): the routine page's trigger card, each trigger a
     * sentence of tokens with its filters below. `add`: only the page's Add
     * trigger, for the tray under that card.
     */
    layout?: 'rows' | 'add';
    /** Triggers, by id, missing a value they need before creating. */
    missing?: readonly string[];
  }
) {
  const ids = () => props.triggers.map((trigger) => trigger.id);
  const find = (id: string) =>
    props.triggers.find((trigger) => trigger.id === id);
  const replace = (id: string, value: RoutineTriggerDraft) =>
    props.onChange(
      props.triggers.map((trigger) => (trigger.id === id ? value : trigger))
    );
  const remove = (id: string) =>
    props.onChange(props.triggers.filter((trigger) => trigger.id !== id));
  const add = (trigger: RoutineTriggerDraft) =>
    props.onChange([...props.triggers, trigger]);
  const slots = () => ({
    renderEventLabel: props.renderEventLabel,
    renderEventScope: props.renderEventScope,
    renderEventSettings: props.renderEventSettings,
    renderEventCondition: props.renderEventCondition,
    renderInboxPicker: props.renderInboxPicker,
    renderInboxesLabel: props.renderInboxesLabel,
    renderEventGroup: props.renderEventGroup,
    offerEvents: props.offerEvents,
    hiddenEvents: props.hiddenEvents,
  });
  return (
    <Switch>
      <Match when={props.layout === 'add'}>
        <AddTrigger
          {...slots()}
          label="Add trigger"
          variant="ghost"
          size="sm"
          onAdd={add}
        />
      </Match>
      <Match when={true}>
        <div class="flex min-w-0 flex-col gap-3.5">
          <For each={ids()}>
            {(id, index) => (
              <Show when={find(id)}>
                {(trigger) => (
                  <>
                    <Show when={index() > 0}>
                      <div class="flex items-center gap-2.5 text-xs text-ink-extra-muted">
                        <span class="h-px flex-1 bg-edge-divider" />
                        or
                        <span class="h-px flex-1 bg-edge-divider" />
                      </div>
                    </Show>
                    <TriggerSentence
                      {...slots()}
                      trigger={trigger()}
                      missing={props.missing?.includes(id)}
                      onSave={(value) => replace(id, value)}
                      onRemove={() => remove(id)}
                    />
                  </>
                )}
              </Show>
            )}
          </For>
        </div>
      </Match>
    </Switch>
  );
}
