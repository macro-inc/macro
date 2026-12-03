import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import CircleDashedIcon from '@icon/system/regular/circle-dashed.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import ClockCounterIcon from '@icon/system/regular/clock-counter-clockwise.svg';
import MinusCircleIcon from '@icon/system/regular/minus-circle.svg';
import UserIcon from '@icon/system/regular/user.svg';
import { RoutineKnobEntityType } from '@service-scheduled-action/generated/schemas/routineKnobEntityType';
import { Button, cn } from '@ui';
import { For, type JSX, Match, Show, Switch } from 'solid-js';
import { entityNoun, type Knob } from '../core/knobs';
import type {
  TemplateReference,
  TemplateSuggestion,
} from '../core/template-draft';
import { RoutineSurface } from './routine-editor';
import { KnobControl } from './routine-step-knobs';

/** Where a template draft stands, as `templateReview` reads it. */
export type TemplateReviewState = {
  picks: { reference: TemplateReference; done: boolean }[];
  remaining: number;
  suggestions: TemplateSuggestion[];
  notes: TemplateReference[];
};

/** "a channel", "a document", or "an item" for a kind no knob names. */
function aKind(kind: string) {
  const knobType = Object.values(RoutineKnobEntityType).find(
    (type) => type === kind
  );
  const noun = knobType ? entityNoun(knobType) : kind;
  return `${/^[aeiou]/.test(noun) ? 'an' : 'a'} ${noun}`;
}

/** One line of the review: a status glyph, what it is, and its control. */
function ReviewRow(props: {
  icon: JSX.Element;
  label: JSX.Element;
  detail?: JSX.Element;
  children?: JSX.Element;
}) {
  return (
    <li class="flex min-h-11 items-center gap-3 border-t border-edge-divider px-6 py-2 first:border-t-0 @max-[600px]/routine:flex-wrap @max-[600px]/routine:px-4">
      <span class="flex size-4 shrink-0 items-center justify-center">
        {props.icon}
      </span>
      <span class="flex min-w-0 flex-1 flex-col">
        <span class="text-sm text-ink wrap-anywhere">{props.label}</span>
        <Show when={props.detail}>
          {(detail) => (
            <span class="text-xs text-ink-muted wrap-anywhere">{detail()}</span>
          )}
        </Show>
      </span>
      <Show when={props.children}>
        <span class="flex min-w-0 max-w-[60%] shrink-0 items-center gap-2 text-sm @max-[600px]/routine:w-full @max-[600px]/routine:max-w-none @max-[600px]/routine:pl-7">
          {props.children}
        </span>
      </Show>
    </li>
  );
}

function ReviewGroup(props: { label: string; children: JSX.Element }) {
  return (
    <div role="group" aria-label={props.label} class="grid min-w-0">
      <h3
        aria-hidden="true"
        class="border-t border-edge-divider px-6 pb-1 pt-3 text-xs font-medium text-ink-muted @max-[600px]/routine:px-4"
      >
        {props.label}
      </h3>
      <ul class="grid min-w-0">{props.children}</ul>
    </div>
  );
}

/** What a reference filled in or left out for the viewer, in one line. */
function noteText(reference: TemplateReference, authorName: string) {
  if (reference.at.part === 'time_zone')
    return `Runs in your time zone (${reference.label.replaceAll('_', ' ')})`;
  if (reference.state === 'left_out')
    return `Left out ${reference.label}, ${aKind(reference.kind)} you can’t open; its name stays as text`;
  if (reference.at.part === 'knob')
    return `${reference.label}: you instead of ${authorName}`;
  return `Mentions you instead of ${authorName}`;
}

function pickDetail(reference: TemplateReference) {
  if (reference.at.part === 'trigger_scope')
    return 'Choose yours in the trigger below';
  if (reference.at.part === 'once') return 'Pick a time in the trigger below';
  return `${aKind(reference.kind)} of yours`;
}

/**
 * A routine opened from someone's shared template, above its page: what the
 * viewer must still pick before it can be created, the author's values that
 * are suggestions to keep or change, and what was filled in or left out.
 * Each value is changed with the same editor its step uses.
 */
export function TemplateReview(props: {
  authorName: string;
  review: TemplateReviewState;
  /** The knob a pick or suggestion sits on, by `knob:<step>:<name>`. */
  knob(step: string, name: string): Knob | undefined;
  onKnob(step: string, name: string, value: Knob['value']): void;
  /** Keep the author's suggestions as they are. */
  onAccept(keys: string[]): void;
  disabled?: boolean;
}) {
  const knobPicks = () =>
    props.review.picks.flatMap((pick) =>
      pick.reference.at.part === 'knob'
        ? [{ ...pick, at: pick.reference.at }]
        : []
    );
  const otherPicks = () =>
    props.review.picks.filter((pick) => pick.reference.at.part !== 'knob');
  const status = () => {
    const remaining = props.review.remaining;
    if (remaining === 1) return 'Pick 1 thing of yours to create it';
    if (remaining > 1) return `Pick ${remaining} things of yours to create it`;
    return 'Ready to create';
  };
  return (
    <section aria-label={`From ${props.authorName}’s template`}>
      <RoutineSurface class="flex-col">
        <div class="flex min-w-0 items-start gap-3 px-6 py-4 @max-[600px]/routine:flex-wrap @max-[600px]/routine:px-4">
          <ClockCounterIcon class="mt-0.5 size-4 shrink-0 text-ink-muted" />
          {/* On a narrow page the text takes the row and the button wraps under it. */}
          <div class="grid min-w-0 flex-1 gap-0.5 @max-[600px]/routine:basis-[calc(100%-1.75rem)]">
            <span class="text-sm text-ink-muted">
              From {props.authorName}’s template
            </span>
            <span
              class={cn(
                'text-base font-medium',
                props.review.remaining ? 'text-ink' : 'text-success'
              )}
              role="status"
            >
              {status()}
            </span>
            <Show when={props.review.suggestions.length}>
              {(count) => (
                <span class="text-sm text-ink-muted">
                  {count() === 1
                    ? `1 value is ${props.authorName}’s suggestion.`
                    : `${count()} values are ${props.authorName}’s suggestions.`}{' '}
                  Keep them or change them to yours.
                </span>
              )}
            </Show>
          </div>
          <Show when={props.review.suggestions.length}>
            <Button
              variant="secondary"
              size="sm"
              class="shrink-0 @max-[600px]/routine:ml-7"
              disabled={props.disabled}
              onClick={() =>
                props.onAccept(props.review.suggestions.map((item) => item.key))
              }
            >
              Keep all suggestions
            </Button>
          </Show>
        </div>
        <Show when={props.review.picks.length}>
          <ReviewGroup label="To pick">
            <For each={knobPicks()}>
              {(pick) => {
                const at = pick.at;
                return (
                  <ReviewRow
                    icon={
                      pick.done ? (
                        <CheckCircleIcon class="size-4 text-success" />
                      ) : (
                        <CircleDashedIcon class="size-4 text-accent" />
                      )
                    }
                    label={pick.reference.label}
                    detail={
                      pick.done
                        ? undefined
                        : `${props.authorName}’s pick is private to them. Pick ${aKind(pick.reference.kind)} of yours.`
                    }
                  >
                    <Show when={props.knob(at.step, at.knob)}>
                      {(knob) => (
                        <KnobControl
                          knob={knob()}
                          emptyText={`Pick ${aKind(pick.reference.kind)}`}
                          onChange={(value) =>
                            props.onKnob(at.step, at.knob, value)
                          }
                        />
                      )}
                    </Show>
                  </ReviewRow>
                );
              }}
            </For>
            <For each={otherPicks()}>
              {(pick) => (
                <ReviewRow
                  icon={
                    pick.done ? (
                      <CheckCircleIcon class="size-4 text-success" />
                    ) : (
                      <CircleDashedIcon class="size-4 text-accent" />
                    )
                  }
                  label={pick.reference.label}
                  detail={pick.done ? undefined : pickDetail(pick.reference)}
                />
              )}
            </For>
          </ReviewGroup>
        </Show>
        <Show when={props.review.suggestions.length}>
          <ReviewGroup label={`Suggested by ${props.authorName}`}>
            <For each={props.review.suggestions}>
              {(suggestion) => (
                <Switch>
                  <Match when={suggestion.kind === 'knob' && suggestion}>
                    {(item) => (
                      <ReviewRow
                        icon={<span class="size-2 rounded-full bg-accent" />}
                        label={
                          item().knob.type === 'question'
                            ? 'AI decides whether'
                            : item().knob.label
                        }
                      >
                        <KnobControl
                          knob={item().knob}
                          suggested
                          onAccept={() => props.onAccept([item().key])}
                          onChange={(value) =>
                            props.onKnob(item().step, item().knob.name, value)
                          }
                        />
                        <Button
                          variant="ghost"
                          size="sm"
                          class="ml-auto"
                          disabled={props.disabled}
                          onClick={() => props.onAccept([item().key])}
                        >
                          Keep
                        </Button>
                      </ReviewRow>
                    )}
                  </Match>
                  <Match when={suggestion.kind === 'reference' && suggestion}>
                    {(item) => (
                      <ReviewRow
                        icon={<span class="size-2 rounded-full bg-accent" />}
                        label={
                          item().reference.at.part === 'trigger_scope'
                            ? item().reference.label
                            : `Mentions ${item().reference.label}`
                        }
                        detail={
                          item().reference.at.part === 'trigger_scope'
                            ? 'The ones you can open; change them in the trigger below'
                            : 'In the instructions; edit them to mention yours'
                        }
                      >
                        <Button
                          variant="ghost"
                          size="sm"
                          class="ml-auto"
                          disabled={props.disabled}
                          onClick={() => props.onAccept([item().key])}
                        >
                          Keep
                        </Button>
                      </ReviewRow>
                    )}
                  </Match>
                </Switch>
              )}
            </For>
          </ReviewGroup>
        </Show>
        <Show when={props.review.notes.length}>
          <ReviewGroup label="Filled in for you">
            <For each={props.review.notes}>
              {(note) => (
                <ReviewRow
                  icon={
                    <Switch
                      fallback={<UserIcon class="size-4 text-ink-muted" />}
                    >
                      <Match when={note.state === 'left_out'}>
                        <MinusCircleIcon class="size-4 text-ink-muted" />
                      </Match>
                      <Match when={note.at.part === 'time_zone'}>
                        <ClockIcon class="size-4 text-ink-muted" />
                      </Match>
                    </Switch>
                  }
                  label={
                    <span class="text-ink-muted">
                      {noteText(note, props.authorName)}
                    </span>
                  }
                />
              )}
            </For>
          </ReviewGroup>
        </Show>
      </RoutineSurface>
    </section>
  );
}
