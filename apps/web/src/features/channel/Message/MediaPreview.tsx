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
  // The viewer follows the item it shows, not its place: an item that gets
  // its URL later joins the list ahead of it (image documents).
  const [selected, setSelected] = createSignal({ id: '', index: 0 });
  const select = (index: number) =>
    setSelected({ id: props.items[index]?.id ?? '', index });
  const selectedIndex = () => {
    const { id, index } = selected();
    if (props.items[index]?.id === id) return index;
    return Math.max(
      0,
      props.items.findIndex((item) => item.id === id)
    );
  };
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
          select(index);
          setViewerOpen(true);
        }}
      />
      <MediaViewerDialog
        items={() => props.items}
        open={viewerOpen()}
        onOpenChange={setViewerOpen}
        currentIndex={selectedIndex}
        onCurrentIndexChange={select}
      />
    </>
  );
}
