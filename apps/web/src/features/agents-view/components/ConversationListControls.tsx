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
import { batch } from 'solid-js';
import {
  activeFilterCount,
  type ConversationFilterCategory,
  type ConversationFilters,
  type ConversationGrouping,
  type PullRequestFilter,
  type StatusFilter,
} from '../core/conversation-filters';
import type { AgentsMode } from '../core/mode';

type FilterValue = AgentsMode | StatusFilter | PullRequestFilter;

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
    get label() {
      return t('agentsView.typeChat');
    },
    icon: () => <ChatIcon class="size-3.5 text-ink-muted" />,
  },
  {
    id: 'code',
    get label() {
      return t('agentsView.typeCode');
    },
    icon: () => <CodeIcon class="size-3.5 text-ink-muted" />,
  },
];

const STATUS_OPTIONS: ListControlOption<StatusFilter>[] = [
  {
    id: 'waiting',
    get label() {
      return t('agentsView.statusWaiting');
    },
    icon: statusDot('bg-warning'),
  },
  {
    id: 'working',
    get label() {
      return t('agentsView.statusWorking');
    },
    icon: statusDot('bg-accent'),
  },
  {
    id: 'unread',
    get label() {
      return t('agentsView.statusUnread');
    },
    icon: statusDot('bg-accent'),
  },
  {
    id: 'idle',
    get label() {
      return t('agentsView.statusIdle');
    },
    icon: () => (
      <span class="size-1.5 rounded-full border border-ink-extra-muted" />
    ),
  },
];

const PULL_REQUEST_OPTIONS: ListControlOption<PullRequestFilter>[] = [
  {
    id: 'open',
    get label() {
      return t('agentsView.pullRequestOpen');
    },
    icon: pullRequestIcon('text-success'),
  },
  {
    id: 'draft',
    get label() {
      return t('agentsView.pullRequestDraft');
    },
    icon: pullRequestIcon('text-ink-extra-muted'),
  },
  {
    id: 'merged',
    get label() {
      return t('agentsView.pullRequestMerged');
    },
    icon: pullRequestIcon('text-note', true),
  },
  {
    id: 'closed',
    get label() {
      return t('agentsView.pullRequestClosed');
    },
    icon: pullRequestIcon('text-failure'),
  },
  {
    id: 'none',
    get label() {
      return t('agentsView.pullRequestNone');
    },
    icon: pullRequestIcon('text-ink-extra-muted'),
  },
];

const FILTER_GROUPS: ListFilterGroup<
  ConversationFilterCategory,
  FilterValue
>[] = [
  {
    id: 'type',
    get label() {
      return t('agentsView.filterType');
    },
    options: TYPE_OPTIONS,
  },
  {
    id: 'status',
    get label() {
      return t('agentsView.filterStatus');
    },
    options: STATUS_OPTIONS,
  },
  {
    id: 'pullRequest',
    get label() {
      return t('agentsView.filterPullRequest');
    },
    options: PULL_REQUEST_OPTIONS,
  },
];

const GROUPING_OPTIONS: ListControlOption<ConversationGrouping>[] = [
  {
    id: 'none',
    get label() {
      return t('agentsView.groupNone');
    },
  },
  {
    id: 'status',
    get label() {
      return t('agentsView.groupStatus');
    },
  },
];

export type ConversationListControlsProps = {
  filters: ConversationFilters;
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
  const clearAll = () => {
    batch(() => {
      props.onClearFilters();
      props.onShowUnlistedRunsChange(false);
    });
  };

  return (
    <div class="flex shrink-0 items-center">
      <ListGroupDropdown
        label={t('agentsView.groupConversations')}
        class="size-(--sidebar-control-size)"
        value={props.grouping}
        options={GROUPING_OPTIONS}
        onChange={props.onGroupingChange}
      />
      <ListFilterDropdown
        label={t('agentsView.filterConversations')}
        size={activeCount() ? 'xs' : undefined}
        class={activeCount() ? undefined : 'size-(--sidebar-control-size)'}
        activeCount={activeCount()}
        groups={FILTER_GROUPS}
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
              <Dropdown.Item
                class="text-failure-ink data-highlighted:text-failure-ink"
                onSelect={clearAll}
              >
                {t('viewMenus.clearFilters')}
              </Dropdown.Item>
            </Dropdown.Group>
          </>
        }
      />
    </div>
  );
}
