import { t } from '@app/lib/i18n';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import CircleDashedIcon from '@icon/system/regular/circle-dashed.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import ClockCounterIcon from '@icon/system/regular/clock-counter-clockwise.svg';
import MinusCircleIcon from '@icon/system/regular/minus-circle.svg';
import UserIcon from '@icon/system/regular/user.svg';
import { RoutineKnobEntityType } from '@service-scheduled-action/generated/schemas/routineKnobEntityType';
import { Button, cn } from '@ui';
import { For, type JSX, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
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

/** What the items an event trigger watches are called, by their kind. */
function watchedLabel(kind: string) {
  return match(kind)
    .with('channel', () => t('routineTemplates.watchedChannels'))
    .with('document', () => t('routineTemplates.watchedDocuments'))
    .with('task', () => t('routineTemplates.watchedTasks'))
    .with('email', () => t('routineTemplates.watchedEmail'))
    .with('call', () => t('routineTemplates.watchedCalls'))
    .otherwise(() => t('routineTemplates.watchedItems'));
}

/**
 * What a reference is called: a knob's or mention's own name, or the trigger
 * field it sits in.
 */
function referenceLabel(reference: TemplateReference) {
  return match(reference.at)
    .with({ part: 'trigger_scope' }, () => watchedLabel(reference.kind))
    .with({ part: 'once' }, () => t('routineTemplates.whenItRuns'))
    .otherwise(() => reference.label);
}

/** What a reference filled in or left out for the viewer, in one line. */
function noteText(reference: TemplateReference, authorName: string) {
  if (reference.at.part === 'time_zone')
    return t('routineTemplates.timeZoneNote', {
      zone: reference.label.replaceAll('_', ' '),
    });
  if (reference.state === 'left_out')
    return t('routineTemplates.leftOutNote', {
      name: reference.label,
      item: aKind(reference.kind),
    });
  if (reference.at.part === 'knob')
    return t('routineTemplates.knobYoursNote', {
      label: reference.label,
      name: authorName,
    });
  return t('routineTemplates.mentionYoursNote', { name: authorName });
}

function pickDetail(reference: TemplateReference) {
  if (reference.at.part === 'once')
    return t('routineTemplates.pickTimeInTrigger');
  return t('routineTemplates.chooseInTrigger');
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
  const status = () =>
    props.review.remaining
      ? t('routineTemplates.pickRemaining', { count: props.review.remaining })
      : t('routineTemplates.readyToCreate');
  const heading = () =>
    t('routineTemplates.fromTemplateHeading', { name: props.authorName });
  return (
    <section aria-label={heading()}>
      <RoutineSurface class="flex-col">
        <div class="flex min-w-0 items-start gap-3 px-6 py-4 @max-[600px]/routine:flex-wrap @max-[600px]/routine:px-4">
          <ClockCounterIcon class="mt-0.5 size-4 shrink-0 text-ink-muted" />
          {/* On a narrow page the text takes the row and the button wraps under it. */}
          <div class="grid min-w-0 flex-1 gap-0.5 @max-[600px]/routine:basis-[calc(100%-1.75rem)]">
            <span class="text-sm text-ink-muted">{heading()}</span>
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
                  {t('routineTemplates.suggestionsSummary', {
                    count: count(),
                    name: props.authorName,
                  })}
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
              {t('routineTemplates.keepAll')}
            </Button>
          </Show>
        </div>
        <Show when={props.review.picks.length}>
          <ReviewGroup label={t('routineTemplates.toPick')}>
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
                        : t('routineTemplates.privatePick', {
                            name: props.authorName,
                            item: aKind(pick.reference.kind),
                          })
                    }
                  >
                    <Show when={props.knob(at.step, at.knob)}>
                      {(knob) => (
                        <KnobControl
                          knob={knob()}
                          emptyText={t('routineTemplates.pickItem', {
                            item: aKind(pick.reference.kind),
                          })}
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
                  label={referenceLabel(pick.reference)}
                  detail={pick.done ? undefined : pickDetail(pick.reference)}
                />
              )}
            </For>
          </ReviewGroup>
        </Show>
        <Show when={props.review.suggestions.length}>
          <ReviewGroup
            label={t('routineTemplates.suggestedBy', {
              name: props.authorName,
            })}
          >
            <For each={props.review.suggestions}>
              {(suggestion) => (
                <Switch>
                  <Match when={suggestion.kind === 'knob' && suggestion}>
                    {(item) => (
                      <ReviewRow
                        icon={<span class="size-2 rounded-full bg-accent" />}
                        label={
                          item().knob.type === 'question'
                            ? t('routineTemplates.aiDecidesWhether')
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
                          {t('routineTemplates.keep')}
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
                            ? referenceLabel(item().reference)
                            : t('routineTemplates.mentions', {
                                name: item().reference.label,
                              })
                        }
                        detail={
                          item().reference.at.part === 'trigger_scope'
                            ? t('routineTemplates.scopeDetail')
                            : t('routineTemplates.mentionDetail')
                        }
                      >
                        <Button
                          variant="ghost"
                          size="sm"
                          class="ml-auto"
                          disabled={props.disabled}
                          onClick={() => props.onAccept([item().key])}
                        >
                          {t('routineTemplates.keep')}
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
          <ReviewGroup label={t('routineTemplates.filledIn')}>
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
