import {
  CollapsibleSection,
  SearchBar,
  ViewSidebar,
} from '@app/components/view-shell';
import { ViewCreateMenu } from '@app/features/command/view-create-menu';
import { FavoriteUnreadIndicator } from '@app/features/favorites/FavoriteUnreadIndicator';
import { SidebarRoutineSuggestions } from '@app/features/routine-suggestions/routine-suggestions';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { PrOriginIcon } from '@block-pr/component/PrLinks';
import { PrStatusIcon } from '@block-pr/component/PrStatus';
import { PR_ORIGIN_LABELS, type PrOriginTool } from '@block-pr/data/pr-origin';
import {
  type PrForeignEntityData,
  usePrForeignEntityQuery,
} from '@block-pr/data/queries';
import { prDisplayName, prHtmlUrl } from '@block-pr/util/prKey';
import {
  canOpenInNewTab,
  openInNewTab,
} from '@components/app/tab-layout/open-in-new-tab';
import { ContextMenuContent, MenuItem } from '@core/component/ContextMenu';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { githubLabelColor } from '@entity/components/GithubLabelPill';
import type { GithubPullRequestLabel } from '@entity/types/entity';
import BrowserTabIcon from '@icon/system/regular/arrow-square-out.svg';
import SplitIcon from '@icon/system/regular/columns.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import GitPullRequestIcon from '@icon/system/regular/git-pull-request.svg';
import StarIcon from '@icon/system/regular/star.svg';
import UserIcon from '@icon/system/regular/user.svg';
import UserCircleCheckIcon from '@icon/system/regular/user-circle-check.svg';
import UsersThreeIcon from '@icon/system/regular/users-three.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { selectSidebarTag } from '@property/tags/SidebarTagsSection';
import {
  useFavoritesData,
  useRemoveFavoriteMutation,
} from '@queries/favorites/favorites';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { makePersisted } from '@solid-primitives/storage';
import { TagDot } from '@ui';
import { type Component, createMemo, createSignal, For, Show } from 'solid-js';
import {
  REVIEWS_SCOPES,
  type ReviewsScope,
  type ReviewsStatusTabId,
} from '../reviews-types';
import { RepositoriesPromotion } from './RepositoriesPromotion';
import { ReviewsStatusTabs } from './ReviewsStatusTabs';

const SCOPE_ITEMS: Record<
  ReviewsScope,
  { label: string; icon: Component<{ class?: string }> }
> = {
  all: { label: 'Pull requests', icon: GitPullRequestIcon },
  authored: { label: 'Authored by me', icon: UserIcon },
  assigned: { label: 'Assigned to me', icon: UserCircleCheckIcon },
  involving: { label: 'Involves me', icon: UsersThreeIcon },
  review_requests: { label: 'Review requests', icon: EyeIcon },
};

type OpenReviewHandler = (
  id: string,
  newSplit: boolean,
  options?: { url?: string; forceInApp?: boolean }
) => void;

function ReviewFavoriteRow(props: {
  favorite: Favorite;
  data: PrForeignEntityData;
  onOpenReview: OpenReviewHandler;
  activeForeignEntityId?: string;
}) {
  const removeFavorite = useRemoveFavoriteMutation();
  const name = () =>
    props.data.pullRequest.name ?? prDisplayName(props.data.prRef);

  return (
    <ContextMenu>
      <ContextMenu.Trigger as="div" class="w-full">
        <ViewSidebar.Item
          title={name()}
          active={props.activeForeignEntityId === props.favorite.entityId}
          onClick={(event) =>
            props.onOpenReview(props.favorite.entityId, event.shiftKey, {
              url: props.data.pullRequest.url || prHtmlUrl(props.data.prRef),
            })
          }
        >
          <ViewSidebar.Icon>
            <PrStatusIcon
              status={props.data.pullRequest.status ?? 'open'}
              class="size-4"
            />
          </ViewSidebar.Icon>
          <span class="truncate">{name()}</span>
          <FavoriteUnreadIndicator favorite={props.favorite} />
        </ViewSidebar.Item>
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenuContent class="min-w-56 max-w-[22rem] text-xs text-ink-muted">
          <MenuItem
            icon={SplitIcon}
            text={t('entityActions.openInNewSplit')}
            disabled={!globalSplitManager()?.canAppendSplit()}
            onClick={() => {
              if (globalSplitManager()?.canAppendSplit())
                props.onOpenReview(props.favorite.entityId, true, {
                  forceInApp: true,
                });
            }}
          />
          <Show when={canOpenInNewTab()}>
            <MenuItem
              icon={BrowserTabIcon}
              text={t('entityActions.openInNewTab')}
              onClick={() =>
                openInNewTab(() =>
                  props.onOpenReview(props.favorite.entityId, false, {
                    forceInApp: true,
                  })
                )
              }
            />
          </Show>
          <MenuItem
            icon={StarIcon}
            text={t('entityActions.removeFromFavorites')}
            onClick={() =>
              removeFavorite.mutate({
                entityType: 'foreign_entity',
                entityId: props.favorite.entityId,
              })
            }
          />
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  );
}

function ReviewFavoriteItem(props: {
  favorite: Favorite;
  onOpenReview: OpenReviewHandler;
  activeForeignEntityId?: string;
}) {
  const query = usePrForeignEntityQuery(() => props.favorite.entityId);
  const data = () => (query.isPending ? undefined : query.data);

  return (
    <Show when={data()}>
      {(pullRequest) => (
        <ReviewFavoriteRow
          favorite={props.favorite}
          data={pullRequest()}
          onOpenReview={props.onOpenReview}
          activeForeignEntityId={props.activeForeignEntityId}
        />
      )}
    </Show>
  );
}

function ReviewFavorites(props: {
  onOpenReview: OpenReviewHandler;
  activeForeignEntityId?: string;
}) {
  const favoritesData = useFavoritesData({ entityType: ['foreign_entity'] });
  const favorites = createMemo(() =>
    (favoritesData()?.favorites ?? [])
      .filter((favorite) => favorite.entityType === 'foreign_entity')
      .sort((left, right) => left.sortOrder - right.sortOrder)
  );
  const [open, setOpen] = makePersisted(createSignal(true), {
    name: 'reviews-favorites-open',
  });

  return (
    <Show when={favorites().length > 0}>
      <CollapsibleSection.Root
        sectionId="favorites"
        sectionLabel="Favorites"
        open={open()}
        onOpenChange={setOpen}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger>
            <span class="min-w-0 truncate">Favorites</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <ViewSidebar.Nav aria-label="Favorite pull requests">
            <For each={favorites()}>
              {(favorite) => (
                <ReviewFavoriteItem
                  favorite={favorite}
                  onOpenReview={props.onOpenReview}
                  activeForeignEntityId={props.activeForeignEntityId}
                />
              )}
            </For>
          </ViewSidebar.Nav>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </Show>
  );
}

/**
 * GitHub labels among the visible pull requests, drawn like the email Tags
 * section. A row is a destination: choosing a label shows it alone, and
 * choosing the active label clears it.
 */
function ReviewLabels(props: {
  labels: GithubPullRequestLabel[];
  activeLabels: readonly string[];
  onActiveLabelsChange: (labels: string[]) => void;
}) {
  const [open, setOpen] = makePersisted(createSignal(true), {
    name: 'reviews-labels-open',
  });

  return (
    <Show when={props.labels.length > 0}>
      <CollapsibleSection.Root
        sectionId="labels"
        sectionLabel="Labels"
        open={open()}
        onOpenChange={setOpen}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger>
            <span class="min-w-0 truncate">Labels</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <ViewSidebar.Nav aria-label="Pull request labels">
            <For each={props.labels}>
              {(label) => (
                <ViewSidebar.Item
                  title={label.name}
                  active={props.activeLabels.includes(label.name)}
                  onClick={() =>
                    props.onActiveLabelsChange(
                      selectSidebarTag(props.activeLabels, label.name)
                    )
                  }
                >
                  <ViewSidebar.Icon>
                    <TagDot fill={githubLabelColor(label.color)} />
                  </ViewSidebar.Icon>
                  <span class="truncate">{label.name}</span>
                </ViewSidebar.Item>
              )}
            </For>
          </ViewSidebar.Nav>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </Show>
  );
}

/**
 * The tools the visible pull requests were started from, such as Claude or
 * Codex. Like Labels, choosing one shows it alone and choosing it again clears it.
 */
function ReviewAgents(props: {
  tools: readonly PrOriginTool[];
  activeTools: readonly string[];
  onActiveToolsChange: (tools: string[]) => void;
}) {
  const [open, setOpen] = makePersisted(createSignal(true), {
    name: 'reviews-agents-open',
  });

  return (
    <Show when={props.tools.length > 0}>
      <CollapsibleSection.Root
        sectionId="agents"
        sectionLabel="Agents"
        open={open()}
        onOpenChange={setOpen}
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger>
            <span class="min-w-0 truncate">Agents</span>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content>
          <ViewSidebar.Nav aria-label="Pull request agents">
            <For each={props.tools}>
              {(tool) => (
                <ViewSidebar.Item
                  title={t('viewMenus.startedFrom', {
                    origin: PR_ORIGIN_LABELS[tool],
                  })}
                  active={props.activeTools.includes(tool)}
                  onClick={() =>
                    props.onActiveToolsChange(
                      selectSidebarTag(props.activeTools, tool)
                    )
                  }
                >
                  <ViewSidebar.Icon>
                    <PrOriginIcon tool={tool} class="size-4" />
                  </ViewSidebar.Icon>
                  <span class="truncate">{PR_ORIGIN_LABELS[tool]}</span>
                </ViewSidebar.Item>
              )}
            </For>
          </ViewSidebar.Nav>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </Show>
  );
}

export function ReviewsSidebar(props: {
  search: string;
  onSearchChange: (search: string) => void;
  /** The status toggle; omitted when the status selection is custom or the board shows. */
  status?: {
    value: ReviewsStatusTabId | undefined;
    onChange: (value: ReviewsStatusTabId) => void;
  };
  scope: ReviewsScope;
  onScopeChange: (scope: ReviewsScope) => void;
  labels: GithubPullRequestLabel[];
  activeLabels: readonly string[];
  onActiveLabelsChange: (labels: string[]) => void;
  /** Tools the visible pull requests were started from, in display order. */
  agents: readonly PrOriginTool[];
  activeAgents: readonly string[];
  onActiveAgentsChange: (tools: string[]) => void;
  onOpenReview: OpenReviewHandler;
  activeForeignEntityId?: string;
}) {
  return (
    <ViewSidebar.Root reorderId="reviews" aria-label="Reviews navigation">
      <ViewSidebar.Header>
        <div class="flex min-w-0 items-center gap-1">
          <ViewSidebar.CloseButton />
          <ViewSidebar.Title>Reviews</ViewSidebar.Title>
        </div>
      </ViewSidebar.Header>
      <Show when={!isTouchDevice()}>
        <ViewSidebar.Primary>
          <ViewCreateMenu presentation="sidebar" />
        </ViewSidebar.Primary>
      </Show>
      <Show when={isTouchDevice()}>
        <ViewSidebar.Primary class="flex flex-col gap-2">
          <SearchBar
            label="Search reviews"
            placeholder="Search reviews"
            autocomplete="off"
            value={props.search}
            onValueChange={props.onSearchChange}
            class="border-0 bg-ink/5 shadow-none"
            onEscape={() => props.onSearchChange('')}
          />
          <Show when={props.status}>
            {(status) => (
              <ReviewsStatusTabs
                value={status().value}
                onChange={status().onChange}
              />
            )}
          </Show>
        </ViewSidebar.Primary>
      </Show>
      <ViewSidebar.Content>
        <SidebarRoutineSuggestions surface="reviews" />
        <ViewSidebar.Section
          id="views"
          label={t('viewMenus.reviewViews')}
          headerless
        >
          <ViewSidebar.Nav aria-label="Pull request views">
            <For each={REVIEWS_SCOPES}>
              {(scope) => {
                const Icon = SCOPE_ITEMS[scope].icon;
                return (
                  <ViewSidebar.Item
                    active={props.scope === scope}
                    onClick={() => props.onScopeChange(scope)}
                  >
                    <ViewSidebar.Icon>
                      <Icon class="size-4" />
                    </ViewSidebar.Icon>
                    <span class="truncate">{SCOPE_ITEMS[scope].label}</span>
                  </ViewSidebar.Item>
                );
              }}
            </For>
          </ViewSidebar.Nav>
        </ViewSidebar.Section>
        <ReviewFavorites
          onOpenReview={props.onOpenReview}
          activeForeignEntityId={props.activeForeignEntityId}
        />
        <ReviewAgents
          tools={props.agents}
          activeTools={props.activeAgents}
          onActiveToolsChange={props.onActiveAgentsChange}
        />
        <ReviewLabels
          labels={props.labels}
          activeLabels={props.activeLabels}
          onActiveLabelsChange={props.onActiveLabelsChange}
        />
        <RepositoriesPromotion class="mt-auto" />
      </ViewSidebar.Content>
    </ViewSidebar.Root>
  );
}
