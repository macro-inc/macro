import {
  type ListControlOption,
  ListFilterDropdown,
  type ListFilterGroup,
} from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import CodeIcon from '@icon/system/regular/code.svg';
import GitMergeIcon from '@icon/system/regular/git-merge.svg';
import GitPullRequestIcon from '@icon/system/regular/git-pull-request.svg';
import { Dropdown } from '@ui';
import { batch, createMemo, createSignal, Show } from 'solid-js';
import {
  activeFilterCount,
  type ConversationAgentOption,
  type ConversationFilterCategory,
  type ConversationFilters,
  type PullRequestFilter,
  type StatusFilter,
} from '../../core/conversation-filters';
import type { AgentsMode } from '../../core/mode';
import { AgentIcon } from '../AgentGlyph';
import { SessionStatusGlyph } from '../session-status-glyph/session-status-glyph';

/** A selectable value in any category; agent ids are open strings. */
export type ConversationFilterValue = string;
type FilterValue = ConversationFilterValue;

const TYPE_OPTIONS: ListControlOption<AgentsMode>[] = [
  {
    id: 'chat',
    get label() {
      return t('agentWork.chat');
    },
    icon: () => <ChatIcon class="size-3.5" />,
  },
  {
    id: 'code',
    get label() {
      return t('agentWork.code');
    },
    icon: () => <CodeIcon class="size-3.5" />,
  },
];
const STATUS_OPTIONS: ListControlOption<StatusFilter>[] = [
  {
    id: 'waiting',
    get label() {
      return t('agentWork.waitingOnYou');
    },
    icon: () => <SessionStatusGlyph state="waiting" />,
  },
  {
    id: 'working',
    get label() {
      return t('agentWork.rowWorking');
    },
    icon: () => <SessionStatusGlyph state="working" />,
  },
  {
    id: 'unread',
    get label() {
      return t('agentWork.rowUnread');
    },
    icon: () => <SessionStatusGlyph state="unread" />,
  },
  {
    id: 'idle',
    get label() {
      return t('agentWork.idle');
    },
    icon: () => <SessionStatusGlyph state="idle" />,
  },
];
const PR_OPTIONS: ListControlOption<PullRequestFilter>[] = [
  {
    id: 'open',
    get label() {
      return t('agentWork.open');
    },
    icon: () => <GitPullRequestIcon class="size-3.5 text-success" />,
  },
  {
    id: 'draft',
    get label() {
      return t('agentWork.draft');
    },
    icon: () => <GitPullRequestIcon class="size-3.5 text-ink-muted" />,
  },
  {
    id: 'merged',
    get label() {
      return t('agentWork.merged');
    },
    icon: () => <GitMergeIcon class="size-3.5 text-note" />,
  },
  {
    id: 'closed',
    get label() {
      return t('agentWork.closed');
    },
    icon: () => <GitPullRequestIcon class="size-3.5 text-failure" />,
  },
  {
    id: 'none',
    get label() {
      return t('agentWork.noPullRequest');
    },
    icon: () => <GitPullRequestIcon class="size-3.5 text-ink-extra-muted" />,
  },
];

type ConversationFilterGroup = ListFilterGroup<
  ConversationFilterCategory,
  FilterValue
>;

const TYPE_GROUP: ConversationFilterGroup = {
  id: 'type',
  get label() {
    return t('agentWork.typeFilter');
  },
  options: TYPE_OPTIONS,
};

/** An agent's picture, or its mark when it has none. */
export function AgentFilterIcon(props: { agent: ConversationAgentOption }) {
  // A picture that fails to load shows the agent's mark instead.
  const [failed, setFailed] = createSignal(false);
  return (
    <Show
      when={!failed() && props.agent.avatarUrl}
      fallback={
        <AgentIcon
          agent={props.agent}
          class="size-3.5 shrink-0 text-ink-muted"
        />
      }
    >
      {(url) => (
        <img
          src={url()}
          alt=""
          class="size-3.5 shrink-0 rounded-full object-cover"
          onError={() => setFailed(true)}
        />
      )}
    </Show>
  );
}

// One menu option per agent object, so unchanged agents keep their rows.
const AGENT_MENU_OPTIONS = new WeakMap<
  ConversationAgentOption,
  ListControlOption<FilterValue>
>();

function agentMenuOption(
  agent: ConversationAgentOption
): ListControlOption<FilterValue> {
  const cached = AGENT_MENU_OPTIONS.get(agent);
  if (cached) return cached;
  const option: ListControlOption<FilterValue> = {
    id: agent.id,
    get label() {
      return agent.name ?? t('agentWork.unknownAgent');
    },
    icon: () => <AgentFilterIcon agent={agent} />,
  };
  AGENT_MENU_OPTIONS.set(agent, option);
  return option;
}

/** The Agent filter's options, named as the roster or the sessions name them. */
export function agentFilterOptions(
  agents: readonly ConversationAgentOption[]
): ListControlOption<FilterValue>[] {
  return agents.map(agentMenuOption);
}

function agentGroup(
  agents: readonly ConversationAgentOption[]
): ConversationFilterGroup {
  return {
    id: 'agent',
    get label() {
      return t('agentWork.agentFilter');
    },
    get searchPlaceholder() {
      return t('agentWork.searchAgents');
    },
    options: agentFilterOptions(agents),
  };
}

const STATUS_AND_PR_GROUPS: ConversationFilterGroup[] = [
  {
    id: 'status',
    get label() {
      return t('agentWork.statusFilter');
    },
    options: STATUS_OPTIONS,
  },
  {
    id: 'pullRequest',
    get label() {
      return t('agentWork.pullRequestFilter');
    },
    options: PR_OPTIONS,
  },
];

/** Every filter category, with the Agent one only when there are agents. */
export function conversationFilterGroups(
  agents: readonly ConversationAgentOption[]
): ConversationFilterGroup[] {
  return [
    TYPE_GROUP,
    ...(agents.length > 0 ? [agentGroup(agents)] : []),
    ...STATUS_AND_PR_GROUPS,
  ];
}

export type ConversationFiltersProps = {
  filters: ConversationFilters;
  /** The agents the list can be filtered by (`conversationAgentOptions`). */
  agents: readonly ConversationAgentOption[];
  onFilterChange: (
    category: ConversationFilterCategory,
    value: FilterValue,
    selected: boolean
  ) => void;
  onClearFilters: () => void;
  showUnlistedRuns: boolean;
  onShowUnlistedRunsChange: (show: boolean) => void;
};

export function ConversationFiltersControl(props: ConversationFiltersProps) {
  const count = () =>
    activeFilterCount(props.filters) + (props.showUnlistedRuns ? 1 : 0);
  const groups = createMemo(() => conversationFilterGroups(props.agents));
  const clear = () =>
    batch(() => {
      props.onClearFilters();
      props.onShowUnlistedRunsChange(false);
    });
  return (
    <ListFilterDropdown
      label={t('agentWork.filterConversations')}
      size={count() ? 'xs' : 'icon-xs'}
      class={count() ? undefined : 'size-(--sidebar-control-size)'}
      activeCount={count()}
      groups={groups()}
      isSelected={(category, value) =>
        (props.filters[category] as readonly FilterValue[]).includes(value)
      }
      selectedIds={(category) => props.filters[category]}
      onSelectionChange={props.onFilterChange}
      footer={
        <>
          <Dropdown.Group>
            <Dropdown.CheckboxItem
              closeOnSelect
              checked={props.showUnlistedRuns}
              onChange={props.onShowUnlistedRunsChange}
            >
              <span class="flex-1">{t('viewMenus.showHiddenRoutineRuns')}</span>
            </Dropdown.CheckboxItem>
          </Dropdown.Group>
          <Dropdown.Group>
            <Dropdown.Item onSelect={clear}>
              <Dropdown.ItemLabel class="text-failure-ink">
                {t('viewMenus.clearFilters')}
              </Dropdown.ItemLabel>
            </Dropdown.Item>
          </Dropdown.Group>
        </>
      }
    />
  );
}
