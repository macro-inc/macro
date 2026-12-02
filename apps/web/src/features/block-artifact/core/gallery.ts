/**
 * The team gallery's state, as its desktop and touch views read it, and the
 * search that narrows it.
 */

/** What a gallery entry shows. */
export type GalleryItem = {
  documentId: string;
  name: string;
  ownerName: string;
  currentVersion: number;
  updatedAt: string;
  remixCount: number;
};

/** Where the gallery stands. */
export type GalleryStatus = 'loading' | 'error' | 'no-team' | 'ready';

/** What both gallery views read and do. */
export type ArtifactGalleryModel = {
  status: () => GalleryStatus;
  /** The entries the search keeps, in the gallery's order. */
  items: () => GalleryItem[];
  /** How many entries the gallery has, searched or not. */
  total: () => number;
  search: () => string;
  setSearch: (search: string) => void;
  retry: () => void;
  /** The entry being remixed, while one is. */
  remixingId: () => string | undefined;
  open: (documentId: string, shiftKey?: boolean) => void;
  remix: (documentId: string) => void;
};

/**
 * The entries whose name or owner holds every word of `search`, ignoring
 * case; all of them for an empty search.
 */
export function searchGallery(
  items: readonly GalleryItem[],
  search: string
): GalleryItem[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [...items];
  return items.filter((item) => {
    const text = `${item.name} ${item.ownerName}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}
