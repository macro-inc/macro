import { createSignal, For, type JSX, Show } from 'solid-js';
import {
  type Knob,
  knobsOutsideSentence,
  sentenceParts,
  unusableInStep,
  withKnobValue,
} from '../core/knobs';
import type { CodeStepDraft } from '../core/routine-steps';
import { StepChange, StepRevision } from './routine-step-change';
import {
  KnobSettings,
  type KnobSuggestion,
  StepSentence,
} from './routine-step-knobs';
import { Field, useSteps } from './routine-steps';

/** A short muted note under a step's settings. */
export function StepNote(props: { children: JSX.Element }) {
  return <p class="text-xs text-ink-muted">{props.children}</p>;
}

/**
 * A code step: what it does in its owner's words, with its knobs to change
 * in place, and its code when the step's menu shows it. The owner changes
 * the knobs; editing the step asks AI in words for the rest, kept once
 * they've seen it.
 */
export function CodeStepBody(props: {
  step: CodeStepDraft;
  /** Whether it shows where to say what to change, from the step's Edit. */
  editing: boolean;
  onEditing(editing: boolean): void;
  /** Whether its code shows, from the step's menu. */
  showCode: boolean;
  onChange(step: CodeStepDraft): void;
}) {
  const steps = useSteps();
  // A rewrite waiting to be kept or undone; the step is unchanged until then.
  const [revision, setRevision] = createSignal<CodeStepDraft>();
  const sentence = () => {
    const sentence = props.step.sentence;
    return sentence && sentenceParts(sentence, props.step.knobs)
      ? sentence
      : undefined;
  };
  const settings = () => knobsOutsideSentence(sentence(), props.step.knobs);
  // This step's own, by its saved id: a knob of another step can have the
  // same name, and unsaved edits can move the step.
  const unusable = () =>
    unusableInStep(steps.unusableItems(), props.step.output);
  const knobKey = (name: string) => `knob:${props.step.output}:${name}`;
  const suggestion: KnobSuggestion = {
    is: (name) => steps.suggested().includes(knobKey(name)),
    accept: (name) => steps.acceptSuggestion(knobKey(name)),
  };
  const setKnob = (name: string, value: Knob['value']) =>
    props.onChange({
      ...props.step,
      knobs: withKnobValue(props.step.knobs, name, value),
    });
  return (
    <div class="grid min-w-0 gap-2.5">
      <Show when={revision()}>
        {(revised) => (
          <StepRevision
            before={props.step}
            after={revised()}
            onKeep={() => {
              props.onChange(revised());
              setRevision(undefined);
            }}
            onUndo={() => setRevision(undefined)}
          />
        )}
      </Show>
      <Show when={!revision()}>
        <Show
          when={sentence()}
          fallback={
            <Show when={props.step.summary.trim()}>
              {(summary) => <p class="text-sm text-ink-muted">{summary()}</p>}
            </Show>
          }
        >
          {(sentence) => (
            <StepSentence
              sentence={sentence()}
              knobs={props.step.knobs}
              onKnob={setKnob}
              unusable={unusable()}
              suggestion={suggestion}
            />
          )}
        </Show>
        <Show when={settings().length ? settings() : undefined}>
          {(knobs) => (
            <Field label="Settings">
              <KnobSettings
                knobs={knobs()}
                onKnob={setKnob}
                unusable={unusable()}
                suggestion={suggestion}
              />
            </Field>
          )}
        </Show>
        <Show
          when={props.step.problems?.length ? props.step.problems : undefined}
        >
          {(problems) => (
            <div
              role="alert"
              class="grid min-w-0 gap-1.5 rounded-xl border border-failure/30 bg-failure-bg px-3 py-2.5"
            >
              <span class="text-sm text-failure">
                This code doesn’t type-check against Macro’s SDK yet, so the
                routine can’t be saved with it. Draft it again or remove this
                step.
              </span>
              <For each={problems()}>
                {(problem) => (
                  <pre class="min-w-0 select-text select-children overflow-auto whitespace-pre-wrap font-mono text-xs text-ink-muted">
                    {problem}
                  </pre>
                )}
              </For>
            </div>
          )}
        </Show>
        <Show when={props.editing && steps.author}>
          {(author) => (
            <StepChange
              step={props.step}
              author={author()}
              onRevised={(revised) => {
                props.onEditing(false);
                setRevision(revised);
              }}
              onCancel={() => props.onEditing(false)}
            />
          )}
        </Show>
      </Show>
      <Show when={props.showCode}>
        <div class="grid min-w-0 gap-1.5">
          <pre
            aria-label="Code"
            class="max-h-80 min-w-0 select-text select-children overflow-auto rounded-xl border border-edge-frame bg-control px-3 py-2 font-mono text-xs leading-relaxed text-ink"
          >
            <code>{props.step.source}</code>
          </pre>
          <StepNote>
            Written by AI and checked against Macro’s SDK when saved. Change the
            underlined values yourself; Edit in the step’s menu changes the
            rest.
          </StepNote>
        </div>
      </Show>
    </div>
  );
}
