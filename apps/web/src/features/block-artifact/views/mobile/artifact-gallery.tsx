/**
 * The Artifacts page on touch: the view's mobile header over the page's
 * tabs, a search field and a list of rows, each with a small live preview of
 * its page while in view; a tap opens an artifact, Remix remixes it.
 */

import { SearchBar } from '@app/components/view-shell';
import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { For } from 'solid-js';
import { GalleryRow } from '../../components/gallery-entry';
import type { ArtifactsPageModel } from '../../core/gallery';
import { createPreviewSlotPool } from '../../primitives/create-preview-slots';
import { ArtifactsTabs } from '../shared/artifacts-tabs';
import { GalleryBody } from '../shared/gallery-body';

function RowSkeletons() {
  return (
    <ListSkeleton.Root label={t('artifacts.gallery')} class="px-4 pt-2">
      <ListSkeleton.Row class="gap-3 touch:h-14">
        <ListSkeleton.Bar class="h-10 w-16 rounded-md" />
        <ListSkeleton.Bar class="h-4 w-48" />
      </ListSkeleton.Row>
      <ListSkeleton.Row class="gap-3 touch:h-14">
        <ListSkeleton.Bar class="h-10 w-16 rounded-md" />
        <ListSkeleton.Bar class="h-4 w-40" />
      </ListSkeleton.Row>
      <ListSkeleton.Row class="gap-3 touch:h-14">
        <ListSkeleton.Bar class="h-10 w-16 rounded-md" />
        <ListSkeleton.Bar class="h-4 w-56" />
      </ListSkeleton.Row>
    </ListSkeleton.Root>
  );
}

export function MobileArtifactGalleryView(props: {
  model: ArtifactsPageModel;
}) {
  const slots = createPreviewSlotPool();
  return (
    <div class="flex size-full min-h-0 min-w-0 flex-col pt-(--mobile-content-inset-top)">
      <MobileHeader>
        <MobileHeader.Title label={t('artifacts.gallery')} />
      </MobileHeader>
      <div class="flex flex-col gap-2 px-4 pb-2">
        <ArtifactsTabs model={props.model} wrap />
        <SearchBar
          label={t('artifacts.gallerySearch')}
          placeholder={t('artifacts.gallerySearch')}
          value={props.model.search()}
          onValueChange={props.model.setSearch}
        />
      </div>
      <div class="min-h-0 flex-1 overflow-auto overscroll-none pb-[calc(max(var(--safe-bottom,0px),var(--mobile-content-inset-bottom,0px))+1rem)]">
        <GalleryBody model={props.model} skeleton={<RowSkeletons />}>
          <ul>
            <For each={props.model.items()}>
              {(item) => (
                <GalleryRow
                  item={item}
                  remixing={props.model.remixingId() === item.documentId}
                  slots={slots}
                  onOpen={() => props.model.open(item.documentId)}
                  onRemix={() => props.model.remix(item.documentId)}
                />
              )}
            </For>
          </ul>
        </GalleryBody>
      </div>
    </div>
  );
}
