import { t } from '@app/lib/i18n';
import type {
  RoutineSubRoutine,
  StepProblem,
} from '@service-scheduled-action/generated/schemas';
import { createMemo, For, Show } from 'solid-js';
import type { StepDraft } from '../core/routine-steps';
import type { RoutineTriggerDraft } from '../core/routine-triggers';
import { aiCallsPerRun, runSubject } from '../core/step-headline';
import {
  inlineSubRoutines,
  placeSubRoutines,
  withSubRoutine,
} from '../core/sub-routines';
import {
  type RoutineStepsProps,
  StepList,
  StepsProvider,
} from './routine-steps';
import {
  InlineSubRoutineCard,
  SubRoutineDefinition,
} from './routine-sub-routine';

/**
 * What a run costs, for the Steps heading: the routine page puts it on its
 * line, as other pages put a section's controls.
 */
export function RoutineStepsSummary(props: {
  steps: StepDraft[];
  triggers: RoutineTriggerDraft[];
}) {
  const subject = () => runSubject(props.triggers);
  // A trigger's AI check is a call of its own, before the steps run.
  const calls = () =>
    aiCallsPerRun(props.steps) +
    (props.triggers.some(
      (trigger) => trigger.kind === 'event' && trigger.condition?.trim()
    )
      ? 1
      : 0);
  const cost = () =>
    calls()
      ? `${calls()} AI ${calls() === 1 ? 'call' : 'calls'} per ${subject() ?? 'run'}`
      : undefined;
  return (
    <Show when={cost()}>
      {(text) => <span class="text-xs text-ink-muted">{text()}</span>}
    </Show>
  );
}

/**
 * A routine's steps as numbered cards, each sub-routine it defines nested
 * under the step that spawns it. The page puts `RoutineStepsSummary` on the
 * Steps heading.
 */
export function RoutineSteps(
  props: RoutineStepsProps & {
    /** The sub-routines its program defines, as stored. */
    subRoutines?: RoutineSubRoutine[];
    /** Drafting's type-checker problems on sub-routines' steps. */
    subRoutineProblems?: StepProblem[];
    onSubRoutinesChange?(subRoutines: RoutineSubRoutine[]): void;
    onSubRoutineProblemsChange?(problems: StepProblem[]): void;
  }
) {
  const definitions = () => props.subRoutines ?? [];
  const placement = createMemo(() =>
    placeSubRoutines(props.steps, definitions())
  );
  const Definition = (definition: { id: string }) => (
    <Show when={definitions().find((item) => item.id === definition.id)}>
      {(found) => (
        <SubRoutineDefinition
          definition={found()}
          problems={(props.subRoutineProblems ?? []).filter(
            (item) => item.sub_routine === definition.id
          )}
          slots={props.slots}
          defaultTarget={props.defaultTarget}
          onProblemsChange={(problems) => {
            const all = props.subRoutineProblems ?? [];
            const others = all.filter(
              (item) => item.sub_routine !== definition.id
            );
            // Nothing to drop or keep: most edits.
            if (!problems.length && others.length === all.length) return;
            props.onSubRoutineProblemsChange?.([...others, ...problems]);
          }}
          onPatch={(patch) => {
            // By id, onto the definition as it is now: an icon picked after
            // a rename keeps the new name.
            const current = definitions().find(
              (item) => item.id === definition.id
            );
            if (!current) return;
            props.onSubRoutinesChange?.(
              withSubRoutine(definitions(), definition.id, {
                ...current,
                ...patch,
              })
            );
          }}
        />
      )}
    </Show>
  );
  // Code that creates routines inline, as before definitions: read only.
  const inlineOf = (step: StepDraft) =>
    step.kind === 'code' ? inlineSubRoutines(step.source) : [];
  const Spawned = (spawned: { step: StepDraft }) => {
    const ids = () => placement().byStep.get(spawned.step.id) ?? [];
    const inline = () => inlineOf(spawned.step);
    return (
      <>
        <For each={ids()}>{(id) => <Definition id={id} />}</For>
        <For each={inline()}>
          {(routine) => <InlineSubRoutineCard routine={routine} />}
        </For>
      </>
    );
  };
  return (
    <StepsProvider {...props}>
      <StepList
        steps={props.steps}
        onChange={props.onChange}
        after={Spawned}
        hasAfter={(step) =>
          placement().byStep.has(step.id) || inlineOf(step).length > 0
        }
      />
      {/* Definitions no step spawns yet still save with the routine. */}
      <Show when={placement().unplaced.length > 0}>
        <div class="mt-3 grid min-w-0 gap-2">
          <span class="text-xs font-medium text-ink-muted">
            {t('subRoutines.notSpawned')}
          </span>
          <For each={placement().unplaced}>
            {(id) => <Definition id={id} />}
          </For>
        </div>
      </Show>
    </StepsProvider>
  );
}
