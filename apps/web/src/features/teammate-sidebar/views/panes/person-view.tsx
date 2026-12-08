import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { UserIcon } from '@core/component/UserIcon';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import EraserIcon from '@icon/system/regular/eraser.svg';
import { queryReadyGate } from '@queries/gate';
import type { TeamAgent } from '@service-auth/team-agents';
import { useQuery } from '@tanstack/solid-query';
import { Button, Tabs } from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import {
  actLabel,
  channelLabel,
  feelingWords,
} from '../../components/people-labels';
import {
  ChannelIcon,
  type ChartMoment,
  FeelingChart,
  formatAgo,
  formatDay,
  Nudges,
  OwnerOnlyNote,
  PrivateMark,
  StatusPill,
} from '../../components/people-parts';
import {
  type PersonCard,
  type PersonInteraction,
  usePeopleSource,
} from '../../context/people-source';
import { nudgesOf } from '../../core/people';
import { personCardQueryOptions } from '../../queries/people';
import { PaneError, PaneLoading, PaneMessage } from './pane-states';
import { PeopleNotReady } from './people-not-ready';

type PersonTab = 'opinion' | 'interactions';

/** One person: the agent's opinion of them, and what passed between them. */
export function PersonView(props: {
  agent: TeamAgent;
  personId: string;
  onBack: () => void;
}) {
  const source = usePeopleSource();
  const card = useQuery(() =>
    personCardQueryOptions(source, props.agent.userId, props.personId)
  );
  usePending('teammate.people.card', () => card.isPending);
  // Kept through a failed refetch (FE-48).
  const read = () => (queryReadyGate(card) ? card.data : undefined);
  const person = () => {
    const current = read();
    return current?.state === 'ready' ? current.value : null;
  };

  return (
    <div data-people-person class="flex min-h-0 flex-1 flex-col">
      <div class="px-2 pt-2">
        <Button size="sm" variant="ghost" onClick={() => props.onBack()}>
          <ArrowLeftIcon class="size-4" />
          {t('teammatePeople.back')}
        </Button>
      </div>
      <Switch>
        <Match when={card.isPending}>
          <PaneLoading rows={6} />
        </Match>
        <Match when={card.isError && !read()}>
          <PaneError
            title={t('teammatePeople.failed', { name: props.agent.name })}
            onRetry={() => card.refetch()}
          />
        </Match>
        <Match when={read()?.state !== 'ready' && read()}>
          {(current) => (
            <PeopleNotReady
              read={current()}
              agentName={props.agent.name}
              onRetry={() => card.refetch()}
            />
          )}
        </Match>
        <Match when={!person()}>
          <PaneMessage
            title={t('teammatePeople.missing', { name: props.agent.name })}
          />
        </Match>
        <Match when={person()}>
          {(current) => (
            <>
              <PersonBody agentName={props.agent.name} person={current()} />
              <OwnerOnlyNote name={props.agent.name} />
            </>
          )}
        </Match>
      </Switch>
    </div>
  );
}

function PersonBody(props: { agentName: string; person: PersonCard }) {
  const now = new Date();
  const [tab, setTab] = createSignal<PersonTab>('opinion');
  const met = () =>
    [
      props.person.firstMet &&
        t('teammatePeople.metOn', {
          date: formatDay(props.person.firstMet, now),
        }),
      props.person.interactionCount &&
        t('teammatePeople.interactions', {
          count: props.person.interactionCount,
        }),
    ]
      .filter(Boolean)
      .join(' · ');

  return (
    <div class="flex flex-col gap-4 px-4 pt-2 pb-2">
      <header data-people-head class="flex items-center gap-3">
        <span class="size-12 shrink-0">
          <UserIcon
            id={props.person.id}
            name={props.person.name}
            size="fill"
            suppressClick
            showTooltip={false}
          />
        </span>
        <div class="flex min-w-0 flex-1 flex-col items-start gap-1">
          <h3 class="text-base font-semibold text-ink wrap-anywhere">
            {props.person.name}
          </h3>
          <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
            <StatusPill status={props.person.status} />
            <Show when={met()}>
              <span class="text-xs text-ink-muted">{met()}</span>
            </Show>
          </div>
        </div>
      </header>
      <Tabs
        aria-label={t('teammatePeople.views')}
        size="sm"
        fullWidth
        options={[
          { value: 'opinion', label: t('teammatePeople.opinion') },
          { value: 'interactions', label: t('teammatePeople.interactionLog') },
        ]}
        value={tab()}
        onChange={setTab}
      />
      <Show
        when={tab() === 'opinion'}
        fallback={
          <InteractionLog
            agentName={props.agentName}
            interactions={props.person.interactions}
            forgotten={props.person.forgotten}
            now={now}
          />
        }
      >
        <Opinion agentName={props.agentName} person={props.person} now={now} />
      </Show>
    </div>
  );
}

function Opinion(props: { agentName: string; person: PersonCard; now: Date }) {
  const moments = (): ChartMoment[] =>
    props.person.interactions.flatMap(({ id, at, act, moved }) =>
      nudgesOf(moved).length > 0 ? [{ id, at, act, moved }] : []
    );
  const [chosen, setChosen] = createSignal<string>();
  // The newest moment shows until another is chosen.
  const selectedId = () => chosen() ?? moments()[0]?.id;
  const selected = () =>
    props.person.interactions.find(({ id }) => id === selectedId());

  return (
    <div data-people-opinion class="flex flex-col gap-5">
      <Show when={props.person.forgottenAt}>
        {(at) => (
          <p
            data-people-forgotten
            class="flex items-start gap-2 rounded-lg bg-hover p-3 text-xs text-ink-muted"
          >
            <EraserIcon class="mt-px size-3.5 shrink-0" />
            {t('teammatePeople.forgottenNotice', {
              name: props.agentName,
              date: formatDay(at(), props.now),
            })}
          </p>
        )}
      </Show>
      <Show when={!props.person.forgotten}>
        <Show
          when={props.person.reflection}
          fallback={
            <p class="text-sm text-ink-muted">
              {t('teammatePeople.noReflection', { name: props.agentName })}
            </p>
          }
        >
          {(reflection) => (
            <figure data-people-reflection class="flex flex-col gap-2">
              <blockquote class="text-lg leading-snug font-medium text-ink">
                “{reflection().text}”
              </blockquote>
              <figcaption class="text-xs text-ink-muted">
                {t('teammatePeople.reflectionBy', {
                  name: props.agentName,
                  date: formatDay(reflection().at, props.now),
                })}
              </figcaption>
            </figure>
          )}
        </Show>
      </Show>
      <div class="flex flex-col gap-1 rounded-xl bg-hover p-3">
        <p data-people-words class="text-sm text-ink">
          {feelingWords(props.person.feeling, props.person.known).join(' ')}
        </p>
        <p class="text-xs text-ink-muted">
          {t('teammatePeople.feelingCaption', { name: props.agentName })}
        </p>
      </div>
      <section
        aria-label={t('teammatePeople.overTime')}
        class="flex flex-col gap-3"
      >
        <h4 class="text-xs font-medium text-ink-muted">
          {t('teammatePeople.overTime')}
        </h4>
        <FeelingChart
          series={props.person.series}
          moments={moments()}
          selected={selectedId()}
          onSelect={setChosen}
          label={t('teammatePeople.chart')}
          momentLabel={(moment) =>
            `${t('teammatePeople.moment', { date: formatDay(moment.at, props.now) })}: ${actLabel(moment.act, props.agentName)}`
          }
        />
        <Show
          when={selected()}
          fallback={
            <p class="text-xs text-ink-muted">
              {t('teammatePeople.noMoments', { name: props.agentName })}
            </p>
          }
        >
          {(interaction) => (
            <Moment
              agentName={props.agentName}
              interaction={interaction()}
              forgotten={props.person.forgotten}
              now={props.now}
            />
          )}
        </Show>
      </section>
    </div>
  );
}

/**
 * What happened, in one line: the note, or why there is none. A forgotten
 * person's notes are gone; a private event's note never leaves the computer.
 */
function InteractionNote(props: {
  agentName: string;
  interaction: PersonInteraction;
  forgotten: boolean;
}) {
  const note = () => {
    if (props.interaction.summary) return props.interaction.summary;
    if (props.forgotten) return t('teammatePeople.forgottenLine');
    if (props.interaction.private)
      return t('teammatePeople.privateNote', { name: props.agentName });
    return undefined;
  };
  return (
    <Show when={note()}>
      {(text) => (
        <p
          class="text-sm"
          classList={{
            'text-ink': Boolean(props.interaction.summary),
            'text-ink-muted': !props.interaction.summary,
          }}
        >
          {text()}
        </p>
      )}
    </Show>
  );
}

/** The chosen moment under the chart: when, what kind, what happened, what it moved. */
function Moment(props: {
  agentName: string;
  interaction: PersonInteraction;
  forgotten: boolean;
  now: Date;
}) {
  return (
    <div
      data-people-selected={props.interaction.id}
      class="flex flex-col gap-1.5 rounded-xl border border-edge-muted p-3"
    >
      <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-ink-muted">
        <span class="tabular-nums">
          {formatDay(props.interaction.at, props.now)}
        </span>
        <span class="font-medium text-ink">
          {actLabel(props.interaction.act, props.agentName)}
        </span>
        <Show when={props.interaction.channel}>
          {(channel) => (
            <span class="inline-flex items-center gap-1">
              <ChannelIcon channel={channel()} class="size-3.5" />
              {channelLabel(channel())}
            </span>
          )}
        </Show>
        <Show when={props.interaction.private}>
          <PrivateMark />
        </Show>
      </div>
      <InteractionNote
        agentName={props.agentName}
        interaction={props.interaction}
        forgotten={props.forgotten}
      />
      <Nudges moved={props.interaction.moved} />
    </div>
  );
}

/**
 * The notable things they did, newest first, with what each moved. The
 * teammate keeps no log of everyday messages, so this says so rather than
 * passing for every conversation.
 */
function InteractionLog(props: {
  agentName: string;
  interactions: readonly PersonInteraction[];
  forgotten: boolean;
  now: Date;
}) {
  return (
    <div class="flex flex-col gap-3">
      <p data-people-log-caption class="text-xs text-ink-muted">
        {t('teammatePeople.logCaption', { name: props.agentName })}
      </p>
      <Show
        when={props.interactions.length > 0}
        fallback={
          <p class="text-sm text-ink-muted">{t('teammatePeople.logEmpty')}</p>
        }
      >
        <ol data-people-log class="flex flex-col">
          <For each={props.interactions}>
            {(interaction, index) => (
              <li
                data-people-interaction={interaction.id}
                class="grid grid-cols-[1.75rem_1fr] gap-x-3"
              >
                <div class="flex flex-col items-center">
                  <span class="flex size-7 shrink-0 items-center justify-center rounded-full bg-hover text-ink-muted">
                    <Switch
                      fallback={
                        <span class="size-1.5 rounded-full bg-ink-muted" />
                      }
                    >
                      <Match when={interaction.channel}>
                        {(channel) => (
                          <ChannelIcon channel={channel()} class="size-3.5" />
                        )}
                      </Match>
                      <Match when={props.forgotten}>
                        <EraserIcon class="size-3.5" />
                      </Match>
                    </Switch>
                  </span>
                  <Show when={index() < props.interactions.length - 1}>
                    <span class="w-px flex-1 bg-edge-muted" />
                  </Show>
                </div>
                <div class="flex min-w-0 flex-col gap-1 pb-4">
                  <div class="flex flex-wrap items-center gap-x-2 gap-y-1 pt-1 text-xs text-ink-muted">
                    <span class="font-medium text-ink">
                      {actLabel(interaction.act, props.agentName)}
                    </span>
                    <Show when={interaction.channel}>
                      {(channel) => <span>{channelLabel(channel())}</span>}
                    </Show>
                    <span class="tabular-nums">
                      {formatAgo(interaction.at, props.now)}
                    </span>
                    <Show when={interaction.private}>
                      <PrivateMark />
                    </Show>
                  </div>
                  <InteractionNote
                    agentName={props.agentName}
                    interaction={interaction}
                    forgotten={props.forgotten}
                  />
                  <Nudges moved={interaction.moved} />
                </div>
              </li>
            )}
          </For>
        </ol>
      </Show>
    </div>
  );
}
