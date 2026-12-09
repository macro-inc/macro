import { formatLocale, t } from '@app/lib/i18n';
import { UserIcon } from '@core/component/UserIcon';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import EnvelopeIcon from '@icon/system/regular/envelope-simple.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import HeartIcon from '@icon/system/regular/heart.svg';
import LockIcon from '@icon/system/regular/lock-simple.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import SmileyIcon from '@icon/system/regular/smiley.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import WarningIcon from '@icon/system/regular/warning.svg';
import { Item } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import {
  agoParts,
  type Feeling,
  type FeelingPoint,
  nudgesOf,
  PEOPLE_DIMENSIONS,
  type PeopleAct,
  type PeopleChannel,
  type PeopleDimension,
  type PeopleStatus,
  type PersonSummary,
} from '../core/people';
import { dimensionLabel, statusLabel } from './people-labels';

/** "3 days ago", in the interface language. */
export function formatAgo(at: string, now: Date): string {
  const { value, unit } = agoParts(at, now);
  return new Intl.RelativeTimeFormat(formatLocale(), {
    numeric: 'auto',
    style: 'short',
  }).format(value, unit);
}

/** "Nov 3", or "Nov 3, 2025" in another year. */
export function formatDay(at: string, now: Date): string {
  const date = new Date(at);
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
    year: date.getFullYear() === now.getFullYear() ? undefined : 'numeric',
  }).format(date);
}

function StatusIcon(props: { status: PeopleStatus }) {
  return (
    <Switch>
      <Match when={props.status === 'close'}>
        <HeartIcon class="size-3.5" />
      </Match>
      <Match when={props.status === 'friendly'}>
        <SmileyIcon class="size-3.5" />
      </Match>
      <Match when={props.status === 'justMet'}>
        <SparkleIcon class="size-3.5" />
      </Match>
      <Match when={props.status === 'wary'}>
        <EyeIcon class="size-3.5" />
      </Match>
      <Match when={props.status === 'thinIce'}>
        <WarningIcon class="size-3.5" />
      </Match>
    </Switch>
  );
}

/** The relationship in a word, with its tone. */
export function StatusPill(props: { status: PeopleStatus }) {
  return (
    <span
      data-people-status={props.status}
      class="inline-flex h-6 shrink-0 items-center gap-1 rounded-full px-2 text-xs font-medium"
      classList={{
        'bg-pink-bg text-pink-ink': props.status === 'close',
        'bg-amber-bg text-amber-ink': props.status === 'friendly',
        'bg-teal-bg text-teal-ink': props.status === 'justMet',
        'bg-hover text-ink-muted': props.status === 'neutral',
        'bg-blue-bg text-blue-ink': props.status === 'wary',
        'bg-red-bg text-red-ink': props.status === 'thinIce',
      }}
    >
      <StatusIcon status={props.status} />
      {statusLabel(props.status)}
    </span>
  );
}

export function ChannelIcon(props: { channel: PeopleChannel; class?: string }) {
  return (
    <Switch>
      <Match when={props.channel === 'chat'}>
        <ChatIcon class={props.class} />
      </Match>
      <Match when={props.channel === 'call'}>
        <PhoneIcon class={props.class} />
      </Match>
      <Match when={props.channel === 'mail'}>
        <EnvelopeIcon class={props.class} />
      </Match>
    </Switch>
  );
}

/** Said where only the agent and they could see it. */
export function PrivateMark() {
  return (
    <span
      role="img"
      aria-label={t('teammatePeople.private')}
      class="inline-flex text-ink-muted"
    >
      <LockIcon class="size-3.5" />
    </span>
  );
}

/** One person in the list; the whole row opens them. */
export function PersonRow(props: {
  person: PersonSummary;
  now: Date;
  onOpen: () => void;
}) {
  return (
    <Item
      size="sm"
      role="button"
      tabIndex={0}
      data-press-surface
      data-people-row={props.person.id}
      aria-label={props.person.name}
      class="outline-none not-touch:hover:bg-hover focus-visible:outline-2 focus-visible:outline-accent touch:min-h-11"
      onClick={() => props.onOpen()}
      onKeyDown={(event) => {
        if (event.key !== 'Enter' && event.key !== ' ') return;
        event.preventDefault();
        props.onOpen();
      }}
    >
      <span class="size-8 shrink-0">
        <UserIcon
          id={props.person.id}
          name={props.person.name}
          size="fill"
          suppressClick
          showTooltip={false}
        />
      </span>
      <Item.Content class="gap-0">
        <Item.Title class="truncate">{props.person.name}</Item.Title>
        <Item.Description class="truncate text-xs">
          <Show
            when={props.person.lastContact}
            fallback={
              props.person.forgotten ? t('teammatePeople.forgotten') : ''
            }
          >
            {(at) => formatAgo(at(), props.now)}
          </Show>
        </Item.Description>
      </Item.Content>
      <StatusPill status={props.person.status} />
    </Item>
  );
}

/** Each dimension's color on the chart and its legend. */
function dimensionColor(dimension: PeopleDimension): string {
  return match(dimension)
    .with('like', () => 'var(--color-pink)')
    .with('trust', () => 'var(--color-teal)')
    .with('respect', () => 'var(--color-violet)')
    .exhaustive();
}

/** What an act moved: "+Trust", "−−Trust" for a lot, or nothing. */
export function Nudges(props: { moved: Feeling }) {
  const sign = (up: boolean, strong: boolean) => {
    const mark = up ? '+' : '−';
    return strong ? `${mark}${mark}` : mark;
  };
  return (
    <Show
      when={nudgesOf(props.moved).length > 0}
      fallback={
        <span class="text-xs text-ink-muted">
          {t('teammatePeople.movedNothing')}
        </span>
      }
    >
      <span data-people-nudges class="inline-flex flex-wrap gap-1">
        <For each={nudgesOf(props.moved)}>
          {(nudge) => (
            <span
              data-people-nudge={`${nudge.up ? '+' : '-'}${nudge.dimension}`}
              class="inline-flex h-5 items-center rounded-full px-1.5 text-xs font-medium tabular-nums"
              classList={{
                'bg-success-bg text-success-ink': nudge.up,
                'bg-failure-bg text-failure-ink': !nudge.up,
              }}
            >
              {t('teammatePeople.nudge', {
                sign: sign(nudge.up, nudge.strong),
                what: dimensionLabel(nudge.dimension),
              })}
            </span>
          )}
        </For>
      </span>
    </Show>
  );
}

/** A moment on the chart: an interaction that moved the feeling. */
export type ChartMoment = {
  id: string;
  at: string;
  act: PeopleAct;
  moved: Feeling;
};

const CHART_WIDTH = 300;
const CHART_HEIGHT = 120;

/**
 * Like, trust and respect over time, one line each, with a dot for every
 * moment that moved them. A dot is a button: choosing it (or pointing at it)
 * shows what happened. Scaled to the feeling's own range and zero.
 */
export function FeelingChart(props: {
  series: readonly FeelingPoint[];
  moments: readonly ChartMoment[];
  selected?: string;
  onSelect: (id: string) => void;
  label: string;
  momentLabel: (moment: ChartMoment) => string;
}) {
  const values = () =>
    props.series.flatMap((point) =>
      PEOPLE_DIMENSIONS.map((dimension) => point[dimension])
    );
  // The feeling's own range and zero, with headroom, at least 40 tall.
  const top = () => Math.max(10, ...values().map((value) => value * 1.15));
  const bottom = () =>
    Math.min(-10, top() - 40, ...values().map((value) => value * 1.15));
  const start = () => Date.parse(props.series[0]?.at ?? '0');
  const end = () => Date.parse(props.series.at(-1)?.at ?? '0');
  // A moment outside the series (older than its window) sits at its edge.
  const xOf = (at: string) => {
    const share = (Date.parse(at) - start()) / Math.max(1, end() - start());
    return Math.min(1, Math.max(0, share)) * CHART_WIDTH;
  };
  const yOf = (value: number) =>
    6 + ((top() - value) / (top() - bottom())) * (CHART_HEIGHT - 12);
  const line = (dimension: PeopleDimension) =>
    props.series
      .map(
        (point) =>
          `${xOf(point.at).toFixed(1)},${yOf(point[dimension]).toFixed(1)}`
      )
      .join(' ');
  /** The series just after a moment lands, where its dot sits. */
  const after = (at: string) =>
    props.series.find((point) => Date.parse(point.at) >= Date.parse(at)) ??
    props.series.at(-1);
  const dotFor = (moment: ChartMoment) => {
    const dimension = nudgesOf(moment.moved)[0]?.dimension ?? 'like';
    return {
      dimension,
      left: (xOf(moment.at) / CHART_WIDTH) * 100,
      top: (yOf(after(moment.at)?.[dimension] ?? 0) / CHART_HEIGHT) * 100,
    };
  };

  return (
    <div class="flex flex-col gap-2">
      <ul class="flex flex-wrap gap-x-4 gap-y-1 text-xs text-ink-muted">
        <For each={PEOPLE_DIMENSIONS}>
          {(dimension) => (
            <li class="inline-flex items-center gap-1.5">
              <span
                class="h-0.5 w-3 rounded-full"
                style={{ 'background-color': dimensionColor(dimension) }}
              />
              {dimensionLabel(dimension)}
              <span
                data-people-now={dimension}
                class="font-medium text-ink tabular-nums"
              >
                {props.series.at(-1)?.[dimension] ?? 0}
              </span>
            </li>
          )}
        </For>
      </ul>
      <div class="relative h-36 w-full">
        <svg
          role="img"
          aria-label={props.label}
          data-people-chart
          viewBox={`0 0 ${CHART_WIDTH} ${CHART_HEIGHT}`}
          preserveAspectRatio="none"
          class="absolute inset-0 size-full overflow-visible"
        >
          <line
            x1="0"
            x2={CHART_WIDTH}
            y1={yOf(0)}
            y2={yOf(0)}
            class="stroke-edge-muted"
            stroke-dasharray="3 3"
            vector-effect="non-scaling-stroke"
          />
          <For each={PEOPLE_DIMENSIONS}>
            {(dimension) => (
              <polyline
                data-people-line={dimension}
                points={line(dimension)}
                fill="none"
                stroke={dimensionColor(dimension)}
                stroke-width="2"
                stroke-linejoin="round"
                stroke-linecap="round"
                vector-effect="non-scaling-stroke"
              />
            )}
          </For>
        </svg>
        <For each={props.moments}>
          {(moment) => {
            const dot = () => dotFor(moment);
            const chosen = () => props.selected === moment.id;
            return (
              <button
                type="button"
                data-people-moment={moment.id}
                aria-label={props.momentLabel(moment)}
                aria-pressed={chosen()}
                class="absolute flex size-6 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full outline-none focus-visible:outline-2 focus-visible:outline-accent"
                style={{ left: `${dot().left}%`, top: `${dot().top}%` }}
                onClick={() => props.onSelect(moment.id)}
                onPointerEnter={(event) => {
                  if (event.pointerType === 'mouse') props.onSelect(moment.id);
                }}
              >
                <span
                  class="rounded-full border-2 border-panel transition-[width,height] motion-reduce:transition-none"
                  classList={{ 'size-4': chosen(), 'size-2.5': !chosen() }}
                  style={{
                    'background-color': dimensionColor(dot().dimension),
                  }}
                />
              </button>
            );
          }}
        </For>
      </div>
      <div class="flex justify-between text-xs text-ink-muted">
        <span>{t('teammatePeople.daysAgo')}</span>
        <span>{t('teammatePeople.today')}</span>
      </div>
    </div>
  );
}

/** Who can see the pane: only the teammate's owner. */
export function OwnerOnlyNote(props: { name: string }) {
  return (
    <p
      data-people-owner-only
      class="mt-auto px-4 pt-2 pb-4 text-center text-xs text-ink-muted"
    >
      {t('teammatePeople.ownerOnly', { name: props.name })}
    </p>
  );
}
