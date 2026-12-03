import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, ConfirmDialog, ToggleSwitch } from '@ui';
import type { ComponentProps } from 'solid-js';
import { type Component, createSignal, For, Show } from 'solid-js';
import { RoutineEditor } from '../components/routine-editor';
import { TemplateReview } from '../components/template-review';
import type { RoutineEditorSlots } from '../context/routine-slots';
import type {
  RoutineCreatorSource,
  RoutineDraftStorage,
} from '../context/routine-sources';
import type { CreatedRoutineItem, ScheduleDraft } from '../core/draft';
import { type Knob, withKnobValue } from '../core/knobs';
import { draftSteps, withNewDraftSteps } from '../core/routine-draft';
import { codeSteps } from '../core/routine-steps';
import {
  templateReview,
  withSuggestionsReviewed,
  withTemplateSteps,
} from '../core/template-draft';
import { createRoutineComposer } from '../primitives/routine-composer';
import { routineSections } from './routine-sections';

/** Items AI created while drafting, which stay whether or not it's created. */
function CreatedItems(props: {
  label: string;
  items: CreatedRoutineItem[];
  Item: Component<{ item: CreatedRoutineItem }>;
}) {
  return (
    <Show when={props.items.length}>
      <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-ink-muted">
        <span>{props.label}</span>
        <For each={props.items}>{(item) => <props.Item item={item} />}</For>
        <span>They stay even if you don't create the routine.</span>
      </div>
    </Show>
  );
}

/**
 * A routine before it exists: its page, laid out like a saved routine's, that
 * is written only when Create routine succeeds. It starts from the draft New
 * routine left behind (a description, a template, or nothing).
 */
export function RoutineNewView(props: {
  source: RoutineCreatorSource;
  mobileHeader?: ComponentProps<typeof RoutineEditor>['mobileHeader'];
  storage: RoutineDraftStorage;
  slots: RoutineEditorSlots;
  defaultModel: string;
  /** Decisions are answered by the classifier behind trigger conditions. */
  decisionsEnabled: boolean;
  /** One item AI created while drafting, by name. */
  CreatedItem: Component<{ item: CreatedRoutineItem }>;
  /** A person's name, for the author of a template the draft came from. */
  nameOf(userId: string): string;
  onCreated(id: string): void;
  onCancel(): void;
}) {
  const connected = props.slots.createConnectedApps();
  const { draft, change, attempted, formError, submitError, create, discard } =
    createRoutineComposer(
      props.source,
      props.storage,
      props.defaultModel,
      props.onCreated,
      connected
    );
  const pending = () => props.source.pending();
  // A draft opened from a shared template: what is left to pick, and the
  // author's values marked as suggestions until kept or changed.
  const withSteps = withTemplateSteps(withNewDraftSteps);
  const review = () => templateReview(draft(), new Date());
  const remaining = () => review()?.remaining ?? 0;
  const knob = (step: string, name: string) =>
    codeSteps(draftSteps(draft()))
      .find((item) => item.output === step)
      ?.knobs.find((item) => item.name === name);
  const setKnob = (step: string, name: string, value: Knob['value']) =>
    change((current: ScheduleDraft) =>
      withSteps(
        current,
        draftSteps(current).map((item) =>
          item.kind === 'code' && item.output === step
            ? { ...item, knobs: withKnobValue(item.knobs, name, value) }
            : item
        )
      )
    );
  const accept = (keys: readonly string[]) =>
    change((current) => withSuggestionsReviewed(current, keys));
  const leave = () => {
    discard();
    props.onCancel();
  };
  const [confirming, setConfirming] = createSignal(false);
  /** Leaving drops an unsaved routine; one with anything in it asks first. */
  const cancel = () => {
    const current = draft();
    const started =
      current.name.trim() ||
      current.description?.trim() ||
      // A lone Ask AI step is kept as instructions, not steps.
      current.prompt.trim() ||
      current.triggers?.length ||
      current.steps?.length;
    if (started) setConfirming(true);
    else leave();
  };
  return (
    <>
      <RoutineEditor
        mobile={isTouchDevice()}
        mobileHeader={props.mobileHeader}
        {...routineSections({
          draft,
          onChange: change,
          withSteps,
          // A new start remounts the whole page (routine-new.tsx), so the
          // steps never need replacing in place.
          version: () => 0,
          slots: props.slots,
          defaultModel: props.defaultModel,
          decisionsEnabled: props.decisionsEnabled,
          connected,
          runsAs: () => 'You',
          runsAsDescription: 'Steps and AI act with your access.',
          onAcceptSuggestion: (key) => accept([key]),
        })}
        creating
        draft={draft()}
        appearance={draft().appearance}
        off={draft().enabled === false}
        onChange={change}
        disabled={pending()}
        tab="settings"
        onTab={() => {}}
        onBack={cancel}
        notice={
          <Show when={draft().template && review()}>
            {(state) => (
              <TemplateReview
                authorName={props.nameOf(draft().template?.author ?? '')}
                review={state()}
                knob={knob}
                onKnob={setKnob}
                onAccept={accept}
                disabled={pending()}
              />
            )}
          </Show>
        }
        meta={
          <ToggleSwitch
            class="flex-row-reverse"
            label="Enabled"
            labelClass="text-sm font-medium text-ink"
            checked={draft().enabled ?? true}
            disabled={pending()}
            onChange={(enabled) =>
              change((current) => ({ ...current, enabled }))
            }
          />
        }
        feedback={
          <>
            <CreatedItems
              label="Created for this routine:"
              items={(draft().created ?? []).filter((item) => item.used)}
              Item={props.CreatedItem}
            />
            <CreatedItems
              label="Created, not used by this routine:"
              items={(draft().created ?? []).filter((item) => !item.used)}
              Item={props.CreatedItem}
            />
            <Show when={attempted() && formError()}>
              {(message) => (
                <p role="alert" class="text-sm text-failure">
                  {message()}
                </p>
              )}
            </Show>
            <Show when={submitError()}>
              {(message) => (
                <p role="alert" class="text-sm text-failure">
                  {message()}
                </p>
              )}
            </Show>
          </>
        }
        footer={
          <>
            <Show when={remaining()}>
              {(count) => (
                <span class="mr-auto text-sm text-ink-muted">
                  {count() === 1
                    ? 'Pick 1 thing of yours first'
                    : `Pick ${count()} things of yours first`}
                </span>
              )}
            </Show>
            <Button variant="ghost" disabled={pending()} onClick={cancel}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={pending() || remaining() > 0}
              onClick={() => fireAndForget(create(), 'routines')}
            >
              {pending() ? 'Creating…' : 'Create routine'}
            </Button>
          </>
        }
      />
      <ConfirmDialog
        open={confirming()}
        onOpenChange={setConfirming}
        title="Discard this routine?"
        body="It hasn't been created, so its triggers and steps will be lost."
        confirmLabel="Discard"
        cancelLabel="Keep editing"
        tone="danger"
        onConfirm={() => {
          setConfirming(false);
          leave();
        }}
      />
    </>
  );
}
