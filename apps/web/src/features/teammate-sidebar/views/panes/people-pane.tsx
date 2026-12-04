import { t } from '@app/lib/i18n';
import { useUserId } from '@core/context/user';
import ArrowsDownUpIcon from '@icon/system/regular/arrows-down-up.svg';
import CheckIcon from '@icon/system/regular/check.svg';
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
import { peopleListQueryOptions } from '../../queries/people';
import { fixturePeopleSourceFor } from '../../queries/people-fixture';
import { PaneError, PaneLoading, PaneMessage } from './pane-states';
import { PersonView } from './person-view';

function sortLabel(sort: PeopleSort): string {
  return match(sort)
    .with('closeness', () => t('teammatePeople.sortCloseness'))
    .with('recent', () => t('teammatePeople.sortRecent'))
    .exhaustive();
}

/**
 * Who the teammate knows and how it feels about them, for its owner, read
 * only. The records stay on the agent's computer; until teammates expose
 * them, the pane reads invented people (`queries/people-fixture.ts`).
 */
export function PeoplePane(props: { agent: TeamAgent }) {
  const viewer = useUserId();
  const isOwner = () =>
    Boolean(props.agent.createdBy) && props.agent.createdBy === viewer();

  return (
    <div data-teammate-people class="flex min-h-0 flex-1 flex-col">
      <Show
        when={isOwner()}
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
        <PeopleSourceProvider
          source={fixturePeopleSourceFor(props.agent.userId)}
        >
          <PeopleBrowser agent={props.agent} />
        </PeopleSourceProvider>
      </Show>
    </div>
  );
}

/** The list, or one person in its place. */
function PeopleBrowser(props: { agent: TeamAgent }) {
  const [openId, setOpenId] = createSignal<string>();
  // The order outlives a visit to a person.
  const [sort, setSort] = createSignal<PeopleSort>('closeness');
  return (
    <Show
      when={openId()}
      fallback={
        <PeopleList
          agent={props.agent}
          sort={sort()}
          onSort={setSort}
          onOpen={setOpenId}
        />
      }
    >
      {(personId) => (
        <PersonView
          agent={props.agent}
          personId={personId()}
          onBack={() => setOpenId(undefined)}
        />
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
  const people = useQuery(() =>
    peopleListQueryOptions(source, props.agent.userId)
  );
  const everyone = (): readonly PersonSummary[] =>
    people.isPending ? [] : (people.data ?? []);
  const now = new Date();

  return (
    <Switch>
      <Match when={people.isPending}>
        <PaneLoading rows={5} />
      </Match>
      <Match when={people.isError && everyone().length === 0}>
        <PaneError
          title={t('teammatePeople.failed', { name: props.agent.name })}
          onRetry={() => people.refetch()}
        />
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
