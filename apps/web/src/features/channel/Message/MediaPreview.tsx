import { MediaGrid } from '@channel/Media/MediaGrid';
import { MediaViewerDialog } from '@channel/Media/MediaViewerDialog';
import type { MediaItem } from '@channel/Media/media-items';
import { createSignal } from 'solid-js';

type MediaPreviewProps = {
  items: MediaItem[];
  class?: string;
  /** An item whose file failed to load. */
  onError?: (id: string) => void;
  /** An image whose file loaded. */
  onLoad?: (id: string) => void;
  /** Images still waiting for a URL, drawn as tiles after the items. */
  placeholders?: number;
};

export function MediaPreview(props: MediaPreviewProps) {
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  const [viewerOpen, setViewerOpen] = createSignal(false);

  return (
    <>
      <MediaGrid
        items={props.items}
        variant="message"
        class={props.class}
        onError={props.onError}
        onLoad={props.onLoad}
        placeholders={props.placeholders}
        onOpen={(index) => {
          setSelectedIndex(index);
          setViewerOpen(true);
        }}
      />
      <MediaViewerDialog
        items={() => props.items}
        open={viewerOpen()}
        onOpenChange={setViewerOpen}
        currentIndex={selectedIndex}
        onCurrentIndexChange={setSelectedIndex}
      />
    </>
  );
}
