import { t } from '@app/lib/i18n';
import { InlineTitleEditor } from '@core/component/InlineTitleEditor';
import type {
  RoutineSubRoutine,
  StepProblem,
} from '@service-scheduled-action/generated/schemas';
import { Badge, Button, cn, Tooltip } from '@ui';
import {
  createSignal,
  For,
  type JSX,
  onCleanup,
  Show,
  untrack,
} from 'solid-js';
import { match } from 'ts-pattern';
import type { EntityAppearance } from '../../entity-appearance/core/appearance';
import type { SubRoutineIconPicker } from '../context/routine-slots';
import {
  type StepDraft,
  stepsFromWire,
  stepsToWire,
} from '../core/routine-steps';
import type { RoutineTarget } from '../core/routine-target';
import { describeCronExpression } from '../core/routine-triggers';
import {
  type InlineSubRoutine,
  type SubRoutineStart,
  subRoutineStart,
} from '../core/sub-routines';
import { RoutineIcon } from './routine-icon';
import {
  type RoutineStepSlots,
  StepList,
  StepsProvider,
} from './routine-steps';

/** Its steps with the problems drafting found on each code step. */
function withProblems(
  steps: StepDraft[] | undefined,
  problems: readonly StepProblem[]
): StepDraft[] | undefined {
  return steps?.map((step, index) => {
    const found = problems.find((item) => item.index === index)?.problems;
    return step.kind === 'code' && found?.length
      ? { ...step, problems: found }
      : step;
  });
}

/**
 * The problems its steps still carry, at their places now: they follow a
 * step that moves and leave with one that is deleted.
 */
function problemsOf(steps: StepDraft[], id: string): StepProblem[] {
  return steps.flatMap((step, index) =>
    step.kind === 'code' && step.problems?.length
      ? [{ index, sub_routine: id, problems: step.problems }]
      : []
  );
}

/** What starts it, in a pill: "Once · dynamic time". */
function startLabel(start: SubRoutineStart): string {
  return match(start)
    .with({ kind: 'once' }, (once) => {
      const minutes = once.afterMinutes;
      if (minutes === undefined) return t('subRoutines.onceDynamic');
      return minutes >= 60 && minutes % 60 === 0
        ? t('subRoutines.onceAfterHours', { count: minutes / 60 })
        : t('subRoutines.onceAfterMinutes', { count: minutes });
    })
    .with({ kind: 'cron' }, (cron) =>
      t('subRoutines.repeats', {
        schedule: describeCronExpression(cron.schedule) ?? cron.schedule,
      })
    )
    .exhaustive();
}

function startDetails(start: SubRoutineStart): string {
  return match(start)
    .with({ kind: 'once' }, (once) =>
      once.afterMinutes === undefined
        ? t('subRoutines.onceDynamicDetails')
        : t('subRoutines.onceAfterDetails')
    )
    .with({ kind: 'cron' }, (cron) =>
      t('subRoutines.repeatsDetails', { timezone: cron.timezone })
    )
    .exhaustive();
}

function StartPill(props: { label: string; details?: string }) {
  return (
    <Tooltip label={props.details ?? props.label} class="min-w-0 shrink">
      <Badge variant="secondary" size="xs" class="max-w-full truncate">
        {props.label}
      </Badge>
    </Tooltip>
  );
}

/** The tile its icon sits in, as a step's icon sits in its own. */
function IconTile(props: { children: JSX.Element }) {
  return (
    <span class="flex size-6.5 shrink-0 items-center justify-center rounded-[7px] bg-ink/5 text-ink-muted">
      {props.children}
    </span>
  );
}

/** A definition's frame: indented under the step that starts it. */
function SubRoutineFrame(props: {
  label: string;
  header: JSX.Element;
  children: JSX.Element;
}) {
  return (
    <div
      role="group"
      aria-label={props.label}
      data-sub-routine
      class="ml-6 grid min-w-0 gap-2 border-l-2 border-edge-divider py-1 pl-4 @max-[600px]/routine:ml-3 @max-[600px]/routine:pl-3"
    >
      <div class="flex min-h-9 min-w-0 flex-wrap items-center gap-x-2.5 gap-y-1">
        {props.header}
      </div>
      {props.children}
    </div>
  );
}

/**
 * A sub-routine the routine defines, under the step that spawns it: its
 * icon, name, what starts it and the values each spawn gives it, then its
 * own steps to change in place. Saving the routine saves it.
 */
export function SubRoutineDefinition(props: {
  definition: RoutineSubRoutine;
  /** Drafting's type-checker problems on its steps, by index. */
  problems?: StepProblem[];
  /** Applies a change to this definition as it stands when the change lands. */
  onPatch(patch: Partial<RoutineSubRoutine>): void;
  /** The problems still on its steps after they change, by their new index. */
  onProblemsChange?(problems: StepProblem[]): void;
  slots: RoutineStepSlots;
  defaultTarget: RoutineTarget;
}) {
  // Read once: edits made here flow out, and a reload remounts the page.
  const initial = untrack(() =>
    withProblems(stepsFromWire(props.definition.steps), props.problems ?? [])
  );
  const [steps, setSteps] = createSignal(initial ?? []);
  const start = () => subRoutineStart(props.definition);
  const inputs = () => props.definition.inputs ?? [];
  const appearance = () =>
    props.definition.appearance as EntityAppearance | undefined;
  let tile: HTMLButtonElement | undefined;
  let nameBox: HTMLDivElement | undefined;
  // Tab focuses the field inside the trigger, whose own focus handling
  // never hears it: open for that focus here, hover still opens as usual.
  const [nameFocused, setNameFocused] = createSignal(false);
  // A picker left open would change a definition no longer on the page.
  let picker: SubRoutineIconPicker | undefined;
  onCleanup(() => picker?.close());
  const icon = () => (
    <RoutineIcon
      appearance={appearance()}
      trigger="schedule"
      class="size-3.5"
    />
  );
  return (
    <SubRoutineFrame
      label={t('subRoutines.definitionLabel', { name: props.definition.name })}
      header={
        <>
          <Show
            when={props.slots.changeSubRoutineIcon}
            fallback={<IconTile>{icon()}</IconTile>}
          >
            {(change) => (
              <Button
                ref={tile}
                variant="ghost"
                size="icon-sm"
                aria-label={t('subRoutines.changeIcon')}
                tooltip={t('subRoutines.changeIcon')}
                onClick={() => {
                  picker?.close();
                  picker = change()({
                    appearance: appearance() ?? null,
                    name: props.definition.name,
                    anchor: tile,
                    onChange: (next) => props.onPatch({ appearance: next }),
                  });
                }}
              >
                {icon()}
              </Button>
            )}
          </Show>
          {/* The whole name on hover or focus, while the field cuts it short. */}
          <Tooltip.Root
            measureTarget={() => nameBox?.querySelector('input') ?? undefined}
            open={nameFocused() ? true : undefined}
          >
            <Tooltip.Trigger
              as="div"
              ref={nameBox}
              class="flex min-w-0 max-w-full flex-1 basis-40"
              onFocusIn={() => setNameFocused(true)}
              onFocusOut={() => setNameFocused(false)}
            >
              <InlineTitleEditor
                value={props.definition.name}
                placeholder={t('subRoutines.namePlaceholder')}
                ariaLabel={t('subRoutines.nameLabel')}
                class="text-sm font-medium"
                onRename={(name) => props.onPatch({ name })}
              />
            </Tooltip.Trigger>
            <Tooltip.Portal>
              <Tooltip.Content>
                <span class="text-xs">{props.definition.name}</span>
              </Tooltip.Content>
            </Tooltip.Portal>
          </Tooltip.Root>
          <StartPill
            label={startLabel(start())}
            details={startDetails(start())}
          />
        </>
      }
    >
      <Show when={props.definition.description?.trim()}>
        {(description) => (
          <p class="text-sm text-ink-muted wrap-anywhere">{description()}</p>
        )}
      </Show>
      <Show when={inputs().length > 0}>
        <div class="flex min-w-0 flex-wrap items-center gap-1.5">
          <span class="text-xs text-ink-muted">{t('subRoutines.inputs')}</span>
          <For each={inputs()}>
            {(input) => (
              <Tooltip
                label={input.description?.trim() || input.name}
                class="min-w-0"
              >
                <Badge variant="secondary" size="xs" class="font-mono">
                  {input.name}
                </Badge>
              </Tooltip>
            )}
          </For>
        </div>
      </Show>
      <Show
        when={initial}
        fallback={
          <p class="text-sm text-ink-muted">{t('subRoutines.unreadable')}</p>
        }
      >
        {/* Its own steps: AI that writes steps writes the routine's. */}
        <StepsProvider
          steps={steps()}
          onChange={setSteps}
          triggers={[]}
          defaultTarget={props.defaultTarget}
          slots={{ ...props.slots, createStepAuthor: undefined }}
        >
          <StepList
            steps={steps()}
            addable={false}
            onChange={(next) => {
              setSteps(next);
              props.onPatch({ steps: stepsToWire(next) });
              props.onProblemsChange?.(problemsOf(next, props.definition.id));
            }}
          />
        </StepsProvider>
      </Show>
    </SubRoutineFrame>
  );
}

function inlineStartLabel(trigger: string | undefined): string {
  return match(trigger)
    .with('once', () => t('subRoutines.once'))
    .with('cron', () => t('subRoutines.repeating'))
    .otherwise(() => t('subRoutines.startedByEvent'));
}

/**
 * A routine a step's code creates inline, as routines did before they
 * defined sub-routines: shown as far as the code says, to read only.
 */
export function InlineSubRoutineCard(props: { routine: InlineSubRoutine }) {
  return (
    <SubRoutineFrame
      label={props.routine.name ?? t('subRoutines.unnamed')}
      header={
        <>
          <IconTile>
            <RoutineIcon trigger="schedule" class="size-3.5" />
          </IconTile>
          <span
            class={cn(
              'min-w-0 flex-1 basis-40 truncate text-sm font-medium',
              !props.routine.name && 'text-ink-muted'
            )}
          >
            {props.routine.name ?? t('subRoutines.unnamed')}
          </span>
          <Show when={props.routine.trigger}>
            <StartPill label={inlineStartLabel(props.routine.trigger)} />
          </Show>
        </>
      }
    >
      <Show when={props.routine.instructions}>
        {(instructions) => (
          <p class="line-clamp-3 whitespace-pre-wrap text-sm text-ink-muted wrap-anywhere">
            {instructions()}
          </p>
        )}
      </Show>
      <p class="text-xs text-ink-muted">{t('subRoutines.inlineNote')}</p>
    </SubRoutineFrame>
  );
}
