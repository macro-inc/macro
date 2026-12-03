/**
 * The Artifacts page on desktop: a list header with the page's tabs, New
 * (ask an agent) and Search over a grid of cards, each with a picture of
 * its page, opening or remixing its artifact.
 */

import { useViewTabHotkeys } from '@app/components/view-shell';
import {
  ListHeader,
  ListHeaderSearch,
} from '@app/components/view-shell/ListHeader';
import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { t } from '@app/lib/i18n';
import {
  splitRootScope,
  useSplitPanel,
} from '@components/app/split-layout/layoutUtils';
import { Key } from '@solid-primitives/keyed';
import { Card } from '@ui';
import { createSignal, Index } from 'solid-js';
import { GalleryCard } from '../components/gallery-entry';
import type { ArtifactsPageModel, ArtifactsTab } from '../core/gallery';
import { ArtifactsTabs, artifactsTabLabel } from './shared/artifacts-tabs';
import { GalleryBody } from './shared/gallery-body';

function CardSkeletons() {
  return (
    <ListSkeleton.Root
      label={t('artifacts.gallery')}
      class="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-3 pt-2"
    >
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
    </ListSkeleton.Root>
  );
}

export function ArtifactGalleryView(props: { model: ArtifactsPageModel }) {
  const [tabsElement, setTabsElement] = createSignal<HTMLElement>();
  const panel = useSplitPanel();
  if (panel) {
    useViewTabHotkeys<ArtifactsTab>({
      scopeId: splitRootScope(panel),
      enabled: panel.isPanelActive,
      tabs: tabsElement,
      ids: () => props.model.tabs().map((tab) => tab.id),
      activeId: props.model.tab,
      setActiveId: props.model.setTab,
      label: artifactsTabLabel,
    });
  }
  return (
    <div class="flex size-full min-h-0 min-w-0 flex-col">
      <ListHeader
        title={
          <div class="flex min-w-0 items-center gap-3">
            <h1 class="text-sm font-semibold text-ink">
              {t('artifacts.galleryTitle')}
            </h1>
            <ArtifactsTabs model={props.model} size="md" ref={setTabsElement} />
          </div>
        }
      >
        <ViewCreateButton
          presentation="toolbar"
          aria-label={t('artifacts.askAgent')}
          onClick={props.model.askAgent}
        />
        <ListHeaderSearch
          label={t('artifacts.gallerySearch')}
          value={props.model.search()}
          onValueChange={props.model.setSearch}
          registerFocus={() => {}}
        />
      </ListHeader>
      <div class="min-h-0 min-w-0 flex-1 overflow-auto px-4 pb-6">
        <GalleryBody model={props.model} skeleton={<CardSkeletons />}>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-3 pt-2">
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
    </div>
  );
}
