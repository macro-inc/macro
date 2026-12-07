import { formatLocale, t } from '@app/lib/i18n';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import XIcon from '@icon/system/regular/x.svg';
import type { ReplayExample } from '@service-scheduled-action/generated/schemas';
import { Badge, Button, Card, cn } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { CompactRoutineCard } from '../../routines/components/compact-routine-card';
import {
  type SentenceSize,
  StepSentence,
} from '../../routines/components/routine-step-knobs';
import {
  RoutineChain,
  surfaceLook,
} from '../../routines/components/routine-template-strip';
import { type Knob, sentenceText } from '../../routines/core/knobs';
import type {
  SuggestionAction,
  SuggestionChain,
  SuggestionStatus,
} from '../core/suggestions';
import type { RoutineSurface as AppSurface } from '../core/surfaces';

/** What a suggestion card shows. */
export type SuggestionCardModel = {
  title: string;
  /** The part of the app whose icon and tint it shows. */
  look: AppSurface;
  /** The part of the app whose icon its trigger shows. */
  surface: AppSurface;
  chain: SuggestionChain;
  /** The knob sentence, else the summary in words. */
  sentence?: { sentence: string; knobs: Knob[] };
  summary: string;
  action: SuggestionAction;
  status: SuggestionStatus;
  /** Picked for the person by AI. */
  picked: boolean;
  /** A drafted routine, reviewed before it's saved. */
  drafted: boolean;
  /** One of Macro's templates. */
  template: boolean;
  /** Why AI picked it. */
  reason?: string;
  /**
   * For a routine drawn from the person's mail, the newest mail it would
   * have acted on as they did; its reason gives the count.
   */
  examples?: ReplayExample[];
};

type CardHandlers = {
  /** The whole card: opens the routine in the editor, or once on, the routine. */
  onOpen(): void;
  /** Turn on, for AI's catalog picks. */
  onTurnOn(): void;
  onKnob(name: string, value: Knob['value']): void;
};

/** What the card itself does when clicked, as its accessible name. */
function openLabel(model: SuggestionCardModel) {
  const name = model.title;
  if (model.status.kind === 'enabled')
    return t('routineSuggestions.openName', { name });
  if (model.action === 'review')
    return t('routineSuggestions.reviewName', { name });
  if (model.action === 'use') return t('routineSuggestions.useName', { name });
  return t('routineSuggestions.editName', { name });
}

/**
 * The card's title as a button whose hit area covers the whole card, with
 * the card's hover tint and focus ring. Controls on the card (values, Turn
 * on, Not interested) are positioned, so they sit above it. It stays
 * unpositioned when focused (the app positions every :focus-visible
 * element), or the ring would shrink to the title. Long titles wrap.
 */
function CardTarget(props: { model: SuggestionCardModel; onOpen(): void }) {
  return (
    <button
      type="button"
      aria-label={openLabel(props.model)}
      class="min-w-0 text-left text-sm font-medium text-pretty text-ink outline-none after:absolute after:inset-0 after:rounded-xl after:content-[''] not-touch:hover:after:bg-hover focus-visible:static focus-visible:after:ring-2 focus-visible:after:ring-edge-focus"
      onClick={() => props.onOpen()}
    >
      {props.model.title}
    </button>
  );
}

/**
 * Turn on saves a catalog pick. Templates and drafts open in the editor,
 * using a button on the compact card or the card itself elsewhere.
 */
function CardAction(
  props: Pick<CardHandlers, 'onTurnOn'> & {
    model: SuggestionCardModel;
    /** Compact cards have a dedicated button to open the editor or routine. */
    onOpen?: CardHandlers['onOpen'];
  }
) {
  return (
    <Switch>
      <Match when={props.model.status.kind === 'enabled'}>
        <Show
          when={props.onOpen}
          fallback={
            <Badge variant="success" size="xs">
              <CheckIcon class="size-3" aria-hidden="true" />
              {t('routineSuggestions.enabled')}
            </Badge>
          }
        >
          {(open) => (
            <Button
              variant="secondary"
              size="xs"
              aria-label={t('routineSuggestions.openName', {
                name: props.model.title,
              })}
              onClick={() => open()()}
            >
              {t('routineSuggestions.open')}
            </Button>
          )}
        </Show>
      </Match>
      <Match when={props.model.action !== 'turn-on' && props.onOpen}>
        {(open) => (
          <Button
            variant="secondary"
            size="xs"
            aria-label={t(
              props.model.action === 'review'
                ? 'routineSuggestions.reviewDraftName'
                : 'routineSuggestions.useTemplateName',
              { name: props.model.title }
            )}
            onClick={() => open()()}
          >
            {props.model.action === 'review'
              ? t('routineSuggestions.reviewDraft')
              : t('routineSuggestions.useTemplate')}
          </Button>
        )}
      </Match>
      <Match when={props.model.action === 'turn-on'}>
        <Button
          variant="primary"
          size="xs"
          class="relative"
          disabled={props.model.status.kind === 'enabling'}
          aria-label={t('routineSuggestions.turnOnName', {
            name: props.model.title,
          })}
          onClick={() => props.onTurnOn()}
        >
          {props.model.status.kind === 'enabling'
            ? t('routineSuggestions.turningOn')
            : t('routineSuggestions.turnOn')}
        </Button>
      </Match>
      <Match when={props.model.action !== 'turn-on'}>
        <span
          aria-hidden="true"
          class="flex shrink-0 items-center gap-1 text-xs font-medium text-ink-muted not-touch:group-hover/card:text-ink"
        >
          {props.model.action === 'review'
            ? t('routineSuggestions.review')
            : t('routineSuggestions.use')}
          <ArrowRightIcon class="size-3" />
        </span>
      </Match>
    </Switch>
  );
}

/**
 * What it does: the knob sentence, editable in place until it is turned on,
 * else its summary.
 */
function SuggestionText(props: {
  model: SuggestionCardModel;
  size: SentenceSize;
  /** Placement only, e.g. a fixed height. */
  class?: string;
  onKnob: CardHandlers['onKnob'];
}) {
  // What was saved, or is being saved, no longer changes from the card.
  const locked = () =>
    props.model.status.kind === 'enabling' ||
    props.model.status.kind === 'enabled';
  const text = () => {
    const sentence = props.model.sentence;
    return (
      (sentence && sentenceText(sentence.sentence, sentence.knobs)) ||
      props.model.summary
    );
  };
  return (
    <Show
      when={!locked() && props.model.sentence}
      fallback={
        <p
          class={cn(
            'text-ink-muted',
            props.size === 'sm'
              ? 'text-[13px] leading-[22px]'
              : 'text-xs leading-[19px]',
            props.class
          )}
        >
          {text()}
        </p>
      }
    >
      {(sentence) => (
        <StepSentence
          sentence={sentence().sentence}
          knobs={sentence().knobs}
          size={props.size}
          class={props.class}
          onKnob={props.onKnob}
        />
      )}
    </Show>
  );
}

/** The day an example arrived, as "Mar 3". */
function exampleDay(at: string) {
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
  }).format(new Date(at));
}

/** The newest mail a routine drawn from the person's mail would have acted on. */
function Examples(props: { examples: ReplayExample[] }) {
  return (
    <ul
      aria-label={t('routineSuggestions.examplesLabel')}
      class="flex min-w-0 flex-col gap-1"
    >
      <For each={props.examples}>
        {(example) => (
          <li class="flex min-w-0 items-baseline gap-2 text-xs text-ink-muted">
            <span class="min-w-0 flex-1 truncate">
              <span class="text-ink">
                {example.subject || t('routineSuggestions.noSubject')}
              </span>
              {' · '}
              {example.from}
            </span>
            <span class="shrink-0 text-ink-extra-muted">
              {exampleDay(example.at)}
            </span>
          </li>
        )}
      </For>
    </ul>
  );
}

function Failure(props: { status: SuggestionStatus }) {
  return (
    <Show when={props.status.kind === 'failed' && props.status}>
      {(failed) => (
        <p role="alert" class="text-xs text-failure">
          {failed().message}
        </p>
      )}
    </Show>
  );
}

/**
 * A sidebar dialog card with the editable sentence, trigger, and reason.
 */
export function SuggestionCard(
  props: CardHandlers & {
    model: SuggestionCardModel;
    /** Not interested; absent where it can't be dismissed. */
    onDismiss?: () => void;
  }
) {
  return (
    <li class="group/card min-w-0 list-none">
      <Card
        variant="filled"
        depth={3}
        class="relative flex h-full min-w-0 flex-col gap-1.5 p-4"
      >
        <div class="flex min-w-0 items-center gap-2">
          <Dynamic
            component={surfaceLook(props.model.look).icon}
            class={cn('size-4 shrink-0', surfaceLook(props.model.look).tint)}
            aria-hidden="true"
          />
          <span class="flex-1" />
          <Show when={props.model.drafted}>
            <Badge variant="secondary" size="xs">
              {t('routineSuggestions.draft')}
            </Badge>
          </Show>
          <Show when={props.model.picked}>
            <Badge variant="violet" size="xs">
              <SparkleIcon class="size-2.5" aria-hidden="true" />
              {t('routineSuggestions.forYou')}
            </Badge>
          </Show>
          <Show when={!props.model.picked}>
            <Badge variant="secondary" size="xs">
              {t('routineSuggestions.template')}
            </Badge>
          </Show>
          <Show
            when={
              props.onDismiss &&
              props.model.status.kind !== 'enabling' &&
              props.model.status.kind !== 'enabled' &&
              props.onDismiss
            }
          >
            {(dismiss) => (
              <Button
                variant="ghost"
                size="icon-xs"
                class="relative z-[1] -my-1 -mr-1 not-touch:opacity-0 not-touch:group-hover/card:opacity-100 not-touch:focus-visible:opacity-100"
                aria-label={t('routineSuggestions.notInterestedIn', {
                  name: props.model.title,
                })}
                tooltip={t('routineSuggestions.notInterested')}
                onClick={() => dismiss()()}
              >
                <XIcon class="size-3.5" aria-hidden="true" />
              </Button>
            )}
          </Show>
        </div>
        <h3 class="mt-0.5 flex min-w-0">
          <CardTarget model={props.model} onOpen={props.onOpen} />
        </h3>
        <SuggestionText
          model={props.model}
          size="sm"
          class="min-h-11"
          onKnob={props.onKnob}
        />
        <RoutineChain surface={props.model.surface} {...props.model.chain} />
        <Show
          when={props.model.examples?.length ? props.model.examples : undefined}
        >
          {(examples) => <Examples examples={examples()} />}
        </Show>
        <Failure status={props.model.status} />
        <div class="mt-auto flex min-w-0 items-center gap-2 border-t border-edge-divider pt-3">
          <span class="min-w-0 flex-1 text-xs text-pretty text-ink-extra-muted">
            {props.model.reason ??
              (props.model.picked ? '' : t('routineSuggestions.fromMacro'))}
          </span>
          <CardAction model={props.model} onTurnOn={props.onTurnOn} />
        </div>
      </Card>
    </li>
  );
}

/**
 * Why a routine drawn from the person's mail is offered: how often it agreed
 * with what they did (its reason), then the newest mail it would have acted on.
 */
function MailEvidence(props: { reason?: string; examples: ReplayExample[] }) {
  return (
    <div class="flex min-w-0 flex-col gap-1.5">
      <Show when={props.reason}>
        {(reason) => (
          <p class="text-xs text-pretty text-ink-extra-muted">{reason()}</p>
        )}
      </Show>
      <Examples examples={props.examples} />
    </div>
  );
}

/**
 * A compact card for All and Discover. The editor holds the details and
 * inputs; one drawn from the person's mail also shows its evidence.
 */
export function CompactSuggestionCard(
  props: Pick<CardHandlers, 'onOpen' | 'onTurnOn'> & {
    model: SuggestionCardModel;
  }
) {
  return (
    <CompactRoutineCard
      title={props.model.title}
      surface={props.model.look}
      summary={props.model.summary}
      notice={
        <>
          <Show
            when={
              props.model.examples?.length ? props.model.examples : undefined
            }
          >
            {(examples) => (
              <MailEvidence reason={props.model.reason} examples={examples()} />
            )}
          </Show>
          <Failure status={props.model.status} />
        </>
      }
    >
      <Show
        when={
          props.model.action === 'turn-on' &&
          (props.model.status.kind === 'idle' ||
            props.model.status.kind === 'failed')
        }
      >
        <Button
          variant="ghost"
          size="xs"
          aria-label={t('routineSuggestions.editName', {
            name: props.model.title,
          })}
          onClick={props.onOpen}
        >
          {t('routineSuggestions.edit')}
        </Button>
      </Show>
      <CardAction
        model={props.model}
        onOpen={props.onOpen}
        onTurnOn={props.onTurnOn}
      />
    </CompactRoutineCard>
  );
}
