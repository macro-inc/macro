/**
 * The team gallery on touch: the view's mobile header over a search field
 * and a list of rows; a tap opens an artifact, Remix remixes it.
 */

import { SearchBar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { For } from 'solid-js';
import { GalleryRow } from '../../components/gallery-entry';
import type { ArtifactGalleryModel } from '../../core/gallery';
import { GalleryBody } from '../shared/gallery-body';

export function MobileArtifactGalleryView(props: {
  model: ArtifactGalleryModel;
}) {
  return (
    <div class="flex size-full min-h-0 min-w-0 flex-col pt-(--mobile-content-inset-top)">
      <MobileHeader>
        <MobileHeader.Title label={t('artifacts.gallery')} />
      </MobileHeader>
      <div class="px-4 pb-2">
        <SearchBar
          label={t('artifacts.gallerySearch')}
          placeholder={t('artifacts.gallerySearch')}
          value={props.model.search()}
          onValueChange={props.model.setSearch}
        />
      </div>
      <div class="min-h-0 flex-1 overflow-auto overscroll-none pb-[calc(max(var(--safe-bottom,0px),var(--mobile-content-inset-bottom,0px))+1rem)]">
        <GalleryBody model={props.model}>
          <ul>
            <For each={props.model.items()}>
              {(item) => (
                <GalleryRow
                  item={item}
                  remixing={props.model.remixingId() === item.documentId}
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
