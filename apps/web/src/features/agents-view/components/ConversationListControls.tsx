import {
  type ListControlOption,
  ListFilterDropdown,
  type ListFilterGroup,
  ListGroupDropdown,
} from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import CodeIcon from '@icon/system/regular/code.svg';
import GitMergeIcon from '@icon/system/regular/git-merge.svg';
import GitPullRequestIcon from '@icon/system/regular/git-pull-request.svg';
import { cn, Dropdown } from '@ui';
import { batch, createMemo } from 'solid-js';
import {
  activeFilterCount,
  type ConversationAgentOption,
  type ConversationFilterCategory,
  type ConversationFilters,
  type ConversationGrouping,
  type PullRequestFilter,
  type StatusFilter,
} from '../core/conversation-filters';
import type { AgentsMode } from '../core/mode';
import {
  agentFilterOptions,
  type ConversationFilterValue,
} from './conversation-filters/conversation-filters';

type FilterValue = ConversationFilterValue;

const statusDot = (class_: string) => () => (
  <span class={cn('size-1.5 rounded-full', class_)} />
);

const pullRequestIcon =
  (class_: string, merged = false) =>
  () =>
    merged ? (
      <GitMergeIcon class={cn('size-3.5', class_)} />
    ) : (
      <GitPullRequestIcon class={cn('size-3.5', class_)} />
    );

const TYPE_OPTIONS: ListControlOption<AgentsMode>[] = [
  {
    id: 'chat',
    label: 'Chat',
    icon: () => <ChatIcon class="size-3.5 text-ink-muted" />,
  },
  {
    id: 'code',
    label: 'Code',
    icon: () => <CodeIcon class="size-3.5 text-ink-muted" />,
  },
];

const STATUS_OPTIONS: ListControlOption<StatusFilter>[] = [
  { id: 'waiting', label: 'Waiting for you', icon: statusDot('bg-warning') },
  { id: 'working', label: 'Working', icon: statusDot('bg-accent') },
  { id: 'unread', label: 'Unread', icon: statusDot('bg-accent') },
  {
    id: 'idle',
    label: 'Idle',
    icon: () => (
      <span class="size-1.5 rounded-full border border-ink-extra-muted" />
    ),
  },
];

const PULL_REQUEST_OPTIONS: ListControlOption<PullRequestFilter>[] = [
  { id: 'open', label: 'Open', icon: pullRequestIcon('text-success') },
  {
    id: 'draft',
    label: 'Draft',
    icon: pullRequestIcon('text-ink-extra-muted'),
  },
  { id: 'merged', label: 'Merged', icon: pullRequestIcon('text-note', true) },
  { id: 'closed', label: 'Closed', icon: pullRequestIcon('text-failure') },
  {
    id: 'none',
    label: 'No pull request',
    icon: pullRequestIcon('text-ink-extra-muted'),
  },
];

type FilterGroup = ListFilterGroup<ConversationFilterCategory, FilterValue>;

const TYPE_GROUP: FilterGroup = {
  id: 'type',
  label: 'Type',
  options: TYPE_OPTIONS,
};
const STATUS_AND_PR_GROUPS: FilterGroup[] = [
  { id: 'status', label: 'Status', options: STATUS_OPTIONS },
  { id: 'pullRequest', label: 'Pull request', options: PULL_REQUEST_OPTIONS },
];

function filterGroups(
  agents: readonly ConversationAgentOption[]
): FilterGroup[] {
  const agentGroup: FilterGroup = {
    id: 'agent',
    label: 'Agent',
    searchPlaceholder: 'Search agents',
    options: agentFilterOptions(agents),
  };
  return [
    TYPE_GROUP,
    ...(agents.length > 0 ? [agentGroup] : []),
    ...STATUS_AND_PR_GROUPS,
  ];
}

const GROUPING_OPTIONS: ListControlOption<ConversationGrouping>[] = [
  { id: 'none', label: 'None' },
  { id: 'status', label: 'Status' },
];

export type ConversationListControlsProps = {
  filters: ConversationFilters;
  /** The agents the list can be filtered by (`conversationAgentOptions`); none hides the Agent filter. */
  agents?: readonly ConversationAgentOption[];
  grouping: ConversationGrouping;
  onFilterChange: (
    category: ConversationFilterCategory,
    value: FilterValue,
    selected: boolean
  ) => void;
  onClearFilters: () => void;
  onGroupingChange: (grouping: ConversationGrouping) => void;
  /** Whether the list includes unlisted sessions: routine runs it hides by default. */
  showUnlistedRuns: boolean;
  onShowUnlistedRunsChange: (show: boolean) => void;
};

/** The Tasks-style Group and Filter menus for the conversation list. */
export function ConversationListControls(props: ConversationListControlsProps) {
  const isSelected = (
    category: ConversationFilterCategory,
    value: FilterValue
  ) => (props.filters[category] as readonly FilterValue[]).includes(value);
  const activeCount = () =>
    activeFilterCount(props.filters) + (props.showUnlistedRuns ? 1 : 0);
  const groups = createMemo(() => filterGroups(props.agents ?? []));
  const clearAll = () => {
    batch(() => {
      props.onClearFilters();
      props.onShowUnlistedRunsChange(false);
    });
  };

  return (
    <div class="flex shrink-0 items-center">
      <ListGroupDropdown
        label="Group conversations"
        class="size-(--sidebar-control-size)"
        value={props.grouping}
        options={GROUPING_OPTIONS}
        onChange={props.onGroupingChange}
      />
      <ListFilterDropdown
        label="Filter conversations"
        size={activeCount() ? 'xs' : undefined}
        class={activeCount() ? undefined : 'size-(--sidebar-control-size)'}
        activeCount={activeCount()}
        groups={groups()}
        isSelected={isSelected}
        selectedIds={(group) => props.filters[group]}
        onSelectionChange={props.onFilterChange}
        footer={
          <>
            <Dropdown.Group>
              <Dropdown.CheckboxItem
                closeOnSelect
                checked={props.showUnlistedRuns}
                onChange={props.onShowUnlistedRunsChange}
              >
                <span class="flex-1">
                  {t('viewMenus.showHiddenRoutineRuns')}
                </span>
              </Dropdown.CheckboxItem>
            </Dropdown.Group>
            <Dropdown.Group>
              <Dropdown.Item class="text-failure-ink" onSelect={clearAll}>
                {t('viewMenus.clearFilters')}
              </Dropdown.Item>
            </Dropdown.Group>
          </>
        }
      />
    </div>
  );
}
