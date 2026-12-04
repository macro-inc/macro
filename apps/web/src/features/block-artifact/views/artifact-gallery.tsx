/**
 * The Artifacts page on desktop, laid out like the app's other views: a
 * sidebar with New (ask an agent) and the page's lists (All, Yours, Shared
 * with you and, on a team, Team gallery), and beside it a list header with
 * Search over a grid of cards, each with a picture of its page, opening or
 * remixing its artifact.
 */

import { ViewShell, ViewSidebar } from '@app/components/view-shell';
import {
  ListHeader,
  ListHeaderSearch,
} from '@app/components/view-shell/ListHeader';
import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { t } from '@app/lib/i18n';
import SquaresFourIcon from '@icon/system/regular/squares-four.svg';
import UserIcon from '@icon/system/regular/user.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import UsersThreeIcon from '@icon/system/regular/users-three.svg';
import { Key } from '@solid-primitives/keyed';
import { Card } from '@ui';
import { type Component, For, Index, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { GalleryCard } from '../components/gallery-entry';
import type { ArtifactsPageModel, ArtifactsTab } from '../core/gallery';
import { artifactsTabLabel } from './shared/artifacts-tabs';
import { GalleryBody } from './shared/gallery-body';

const TAB_ICONS: Record<ArtifactsTab, Component<{ class?: string }>> = {
  all: SquaresFourIcon,
  yours: UserIcon,
  shared: UsersIcon,
  team: UsersThreeIcon,
};

function CardSkeletons() {
  return (
    <ListSkeleton.Root label={t('artifacts.gallery')}>
      {/* The grid goes inside: Root wraps its children in a box of its own. */}
      <div class="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-3">
        <Index each={Array.from({ length: 6 })}>
          {() => (
            <Card variant="raised">
              <Card.Media class="aspect-[16/10] border-b border-edge-divider" />
              <Card.Header>
                <ListSkeleton.Bar class="h-4 w-1/2" />
                <ListSkeleton.Bar class="h-3 w-3/4" />
              </Card.Header>
              <Card.Footer>
                <span />
                <ListSkeleton.Bar class="h-7 w-28" />
              </Card.Footer>
            </Card>
          )}
        </Index>
      </div>
    </ListSkeleton.Root>
  );
}

/** New, and the page's lists with their counts. */
function ArtifactsSidebar(props: { model: ArtifactsPageModel }) {
  return (
    <ViewSidebar.Root
      reorderId="artifacts"
      aria-label={t('artifacts.sidebarLabel')}
    >
      <ViewSidebar.Header>
        <div class="flex min-w-0 items-center gap-1">
          <ViewSidebar.CloseButton class="shrink-0" />
          <ViewSidebar.Title>{t('artifacts.galleryTitle')}</ViewSidebar.Title>
        </div>
      </ViewSidebar.Header>
      <ViewSidebar.Primary>
        <ViewCreateButton
          presentation="sidebar"
          aria-label={t('artifacts.askAgent')}
          onClick={props.model.askAgent}
        />
      </ViewSidebar.Primary>
      <ViewSidebar.Content>
        <ViewSidebar.Section
          id="lists"
          label={t('artifacts.tabsLabel')}
          headerless
        >
          <ViewSidebar.Nav aria-label={t('artifacts.tabsLabel')}>
            <For each={props.model.tabs()}>
              {(tab) => (
                <ViewSidebar.Item
                  active={props.model.tab() === tab.id}
                  aria-current={
                    props.model.tab() === tab.id ? 'page' : undefined
                  }
                  onClick={() => props.model.setTab(tab.id)}
                  data-artifacts-list={tab.id}
                >
                  <ViewSidebar.Icon>
                    <Dynamic component={TAB_ICONS[tab.id]} class="size-4" />
                  </ViewSidebar.Icon>
                  <span class="min-w-0 flex-1 truncate">
                    {artifactsTabLabel(tab.id)}
                  </span>
                  {/* Counts wait for the list; a 0 while loading would mislead. */}
                  <Show when={props.model.status() !== 'loading'}>
                    <span class="ml-auto shrink-0 text-xs tabular-nums text-ink-extra-muted">
                      {tab.count}
                    </span>
                  </Show>
                </ViewSidebar.Item>
              )}
            </For>
          </ViewSidebar.Nav>
        </ViewSidebar.Section>
      </ViewSidebar.Content>
    </ViewSidebar.Root>
  );
}

export function ArtifactGalleryView(props: { model: ArtifactsPageModel }) {
  // All is the whole page, so the header names the page; a list names itself.
  const title = () =>
    props.model.tab() === 'all'
      ? t('artifacts.galleryTitle')
      : artifactsTabLabel(props.model.tab());
  return (
    <ViewShell.Root
      asidePreferenceKey="artifacts"
      resizable
      aside={{ preserveDuringResize: false }}
    >
      <ViewShell.Aside>
        <ArtifactsSidebar model={props.model} />
      </ViewShell.Aside>
      <ViewShell.Main>
        <ListHeader
          title={<ViewSidebar.Title caret={false}>{title()}</ViewSidebar.Title>}
        >
          <ListHeaderSearch
            label={t('artifacts.gallerySearch')}
            value={props.model.search()}
            onValueChange={props.model.setSearch}
            registerFocus={() => {}}
          />
        </ListHeader>
        <div class="min-h-0 min-w-0 flex-1 overflow-auto px-4 pb-6">
          <GalleryBody model={props.model} skeleton={<CardSkeletons />}>
            <div class="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-3">
              {/* By artifact: a list update keeps each card, and its picture. */}
              <Key each={props.model.items()} by={(item) => item.documentId}>
                {(item) => (
                  <GalleryCard
                    item={item()}
                    remixing={props.model.remixingId() === item().documentId}
                    onOpen={(shiftKey) =>
                      props.model.open(item().documentId, shiftKey)
                    }
                    onRemix={() => props.model.remix(item().documentId)}
                    onAddToHome={
                      props.model.addToHome
                        ? () => props.model.addToHome?.(item())
                        : undefined
                    }
                  />
                )}
              </Key>
            </div>
          </GalleryBody>
        </div>
      </ViewShell.Main>
    </ViewShell.Root>
  );
}
