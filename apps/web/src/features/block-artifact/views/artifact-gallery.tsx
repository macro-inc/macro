/**
 * The team gallery on desktop: a list header with search over a grid of
 * cards, each opening or remixing its artifact.
 */

import {
  ListHeader,
  ListHeaderSearch,
} from '@app/components/view-shell/ListHeader';
import { t } from '@app/lib/i18n';
import { For } from 'solid-js';
import { GalleryCard } from '../components/gallery-entry';
import type { ArtifactGalleryModel } from '../core/gallery';
import { GalleryBody } from './shared/gallery-body';

export function ArtifactGalleryView(props: { model: ArtifactGalleryModel }) {
  return (
    <div class="flex size-full min-h-0 min-w-0 flex-col">
      <ListHeader
        title={
          <h1 class="text-sm font-semibold text-ink">
            {t('artifacts.galleryTitle')}
          </h1>
        }
      >
        <ListHeaderSearch
          label={t('artifacts.gallerySearch')}
          value={props.model.search()}
          onValueChange={props.model.setSearch}
          registerFocus={() => {}}
        />
      </ListHeader>
      <div class="min-h-0 min-w-0 flex-1 overflow-auto px-4 pb-6">
        <GalleryBody model={props.model}>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(18rem,1fr))] gap-3 pt-2">
            <For each={props.model.items()}>
              {(item) => (
                <GalleryCard
                  item={item}
                  remixing={props.model.remixingId() === item.documentId}
                  onOpen={(shiftKey) =>
                    props.model.open(item.documentId, shiftKey)
                  }
                  onRemix={() => props.model.remix(item.documentId)}
                />
              )}
            </For>
          </div>
        </GalleryBody>
      </div>
    </div>
  );
}
