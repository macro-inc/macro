import { t } from '@app/lib/i18n';
import {
  beginInteraction,
  TraceFlow,
  useFlowTrace,
  usePending,
} from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import ArrowsDownUpIcon from '@icon/system/regular/arrows-down-up.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { useAgentOwnerId } from '@queries/team-agents/agent-owner';
import type { TeamAgent } from '@service-auth/team-agents';
import { useQuery } from '@tanstack/solid-query';
import { Dropdown } from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { OwnerOnlyNote, PersonRow } from '../../components/people-parts';
import {
  PeopleSourceProvider,
  usePeopleSource,
} from '../../context/people-source';
import {
  PEOPLE_SORTS,
  type PeopleSort,
  type PersonSummary,
  sortPeople,
} from '../../core/people';
import { harnessPeopleSourceFor } from '../../queries/harness-people-source';
import { peopleListQueryOptions } from '../../queries/people';
import { PaneError, PaneLoading, PaneMessage } from './pane-states';
import { PeopleNotReady } from './people-not-ready';
import { PersonView } from './person-view';

function sortLabel(sort: PeopleSort): string {
  return match(sort)
    .with('closeness', () => t('teammatePeople.sortCloseness'))
    .with('recent', () => t('teammatePeople.sortRecent'))
    .exhaustive();
}

/**
 * Who the teammate knows and how it feels about them, for its owner, read
 * only: the harness reads the records on the teammate's computer
 * (`queries/harness-people-source.ts`). The owner is the teammate's creator
 * while they are on the team, else the team's owner, as the harness decides.
 */
export function PeoplePane(props: { agent: TeamAgent }) {
  const viewer = useUserId();
  const team = useCurrentTeamQuery();
  const ownerId = useAgentOwnerId(() => props.agent.userId);

  return (
    <div data-teammate-people class="flex min-h-0 flex-1 flex-col">
      <Switch
        fallback={
          <PaneMessage
            title={t('teammatePeople.ownerOnlyTitle', {
              name: props.agent.name,
            })}
            description={t('teammatePeople.ownerOnlyDescription', {
              name: props.agent.name,
            })}
          />
        }
      >
        <Match when={!ownerId() && team.isPending}>
          <PaneLoading rows={5} />
        </Match>
        <Match when={ownerId() !== undefined && ownerId() === viewer()}>
          <Show when={props.agent.userId} keyed>
            {(agentUserId) => (
              <PeopleSourceProvider
                source={harnessPeopleSourceFor(agentUserId)}
              >
                <PeopleBrowser agent={props.agent} />
              </PeopleSourceProvider>
            )}
          </Show>
        </Match>
      </Switch>
    </div>
  );
}

/** The list, or one person in its place. */
function PeopleBrowser(props: { agent: TeamAgent }) {
  const [openId, setOpenId] = createSignal<string>();
  // The order outlives a visit to a person.
  const [sort, setSort] = createSignal<PeopleSort>('closeness');
  const open = (personId: string) => {
    // One trace from the click until the person has been read.
    const interaction = beginInteraction('teammate.people.open_person');
    setOpenId(personId);
    interaction.end();
  };
  return (
    <Show
      when={openId()}
      fallback={
        <PeopleList
          agent={props.agent}
          sort={sort()}
          onSort={setSort}
          onOpen={open}
        />
      }
    >
      {(personId) => (
        <TraceFlow name="teammate.people.person" key={personId}>
          <PersonView
            agent={props.agent}
            personId={personId()}
            onBack={() => setOpenId(undefined)}
          />
        </TraceFlow>
      )}
    </Show>
  );
}

function PeopleList(props: {
  agent: TeamAgent;
  sort: PeopleSort;
  onSort: (sort: PeopleSort) => void;
  onOpen: (personId: string) => void;
}) {
  const source = usePeopleSource();
  const trace = useFlowTrace();
  const people = useQuery(() =>
    peopleListQueryOptions(source, props.agent.userId, trace)
  );
  usePending('teammate.people.list', () => people.isPending);
  // Kept through a failed refetch (FE-48).
  const read = () => (people.isPending ? undefined : people.data);
  const everyone = (): readonly PersonSummary[] => {
    const current = read();
    return current?.state === 'ready' ? current.value : [];
  };
  const now = new Date();

  return (
    <Switch>
      <Match when={people.isPending}>
        <PaneLoading rows={5} />
      </Match>
      <Match when={people.isError && !read()}>
        <PaneError
          title={t('teammatePeople.failed', { name: props.agent.name })}
          onRetry={() => people.refetch()}
        />
      </Match>
      <Match when={read()?.state !== 'ready' && read()}>
        {(current) => (
          <PeopleNotReady
            read={current()}
            agentName={props.agent.name}
            onRetry={() => people.refetch()}
          />
        )}
      </Match>
      <Match when={everyone().length === 0}>
        <PaneMessage
          title={t('teammatePeople.emptyTitle', { name: props.agent.name })}
          description={t('teammatePeople.emptyDescription', {
            name: props.agent.name,
          })}
        />
        <OwnerOnlyNote name={props.agent.name} />
      </Match>
      <Match when={everyone().length > 0}>
        <div class="flex items-center justify-between gap-3 px-4 pt-4 pb-2">
          <h3 class="text-base font-semibold text-ink">
            {t('teammatePeople.people')}
          </h3>
          <div class="flex items-center gap-1">
            <span class="text-xs text-ink-muted">
              {t('teammatePeople.count', { count: everyone().length })}
            </span>
            <SortMenu sort={props.sort} onSort={props.onSort} />
          </div>
        </div>
        <ul
          class="flex flex-col px-2 pb-2"
          aria-label={t('teammatePeople.people')}
        >
          <For each={sortPeople(everyone(), props.sort)}>
            {(person) => (
              <li>
                <PersonRow
                  person={person}
                  now={now}
                  onOpen={() => props.onOpen(person.id)}
                />
              </li>
            )}
          </For>
        </ul>
        <OwnerOnlyNote name={props.agent.name} />
      </Match>
    </Switch>
  );
}

function SortMenu(props: {
  sort: PeopleSort;
  onSort: (sort: PeopleSort) => void;
}) {
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        variant="ghost"
        size="icon-sm"
        aria-label={t('teammatePeople.sort')}
        tooltip={`${t('teammatePeople.sort')}: ${sortLabel(props.sort)}`}
      >
        <ArrowsDownUpIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-44 max-w-64">
        <Dropdown.Group>
          <Dropdown.RadioGroup
            value={props.sort}
            onChange={(value) => {
              const sort = PEOPLE_SORTS.find((option) => option === value);
              if (sort) props.onSort(sort);
            }}
          >
            <For each={PEOPLE_SORTS}>
              {(sort) => (
                <Dropdown.RadioItem closeOnSelect value={sort}>
                  <span class="flex-1">{sortLabel(sort)}</span>
                  <Dropdown.ItemIndicator>
                    <CheckIcon class="size-3.5 text-accent" />
                  </Dropdown.ItemIndicator>
                </Dropdown.RadioItem>
              )}
            </For>
          </Dropdown.RadioGroup>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
