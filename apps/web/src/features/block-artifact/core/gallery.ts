/**
 * The Artifacts page's state, as its desktop and touch views read it: the
 * person's own artifacts, the ones shared with them and their team's gallery,
 * merged into one list, split into tabs and narrowed by search.
 */

/** What one artifact on the page shows. */
export type ArtifactItem = {
  documentId: string;
  name: string;
  ownerId: string;
  /** "You" for the person's own, otherwise the owner's name. */
  ownerName: string;
  /** When it was last saved, as an ISO date. */
  updatedAt: string;
  /** Whether the person owns it. */
  mine: boolean;
  /** Set when it is listed in the person's team's gallery. */
  gallery?: { currentVersion: number; remixCount: number };
};

/** The page's tabs; `team` exists only for someone on a team. */
export type ArtifactsTab = 'all' | 'yours' | 'shared' | 'team';

/** Where the page stands. */
export type ArtifactsStatus = 'loading' | 'error' | 'ready';

/** What both views read and do. */
export type ArtifactsPageModel = {
  status: () => ArtifactsStatus;
  /** The tabs shown, in order, with how many artifacts each holds. */
  tabs: () => { id: ArtifactsTab; count: number }[];
  tab: () => ArtifactsTab;
  setTab: (tab: ArtifactsTab) => void;
  /** The current tab's artifacts the search keeps, newest saved first. */
  items: () => ArtifactItem[];
  /** How many artifacts the current tab holds, searched or not. */
  tabTotal: () => number;
  /** How many artifacts the person can find on the page at all. */
  total: () => number;
  search: () => string;
  setSearch: (search: string) => void;
  retry: () => void;
  /** The artifact being remixed, while one is. */
  remixingId: () => string | undefined;
  open: (documentId: string, shiftKey?: boolean) => void;
  remix: (documentId: string) => void;
  /**
   * Add it to the person's Home, remixing a team gallery listing they don't
   * own first; absent where Home widgets are off.
   */
  addToHome?: (item: ArtifactItem) => void;
  /** Start an agent conversation, which is how an artifact is made. */
  askAgent: () => void;
};

/** A document of file type `artifact` the person can open. */
export type ArtifactDocument = {
  documentId: string;
  name: string;
  ownerId: string;
  updatedAt: string;
};

/** An artifact listed in the person's team's gallery. */
export type GalleryListing = ArtifactDocument & {
  currentVersion: number;
  remixCount: number;
};

/**
 * One list from the documents the person can open and their team's gallery,
 * each artifact once and newest saved first. A gallery listing adds its
 * version and remix count to the same document.
 */
export function mergeArtifacts(args: {
  documents: readonly ArtifactDocument[];
  gallery: readonly GalleryListing[];
  userId: string | undefined;
  ownerName: (ownerId: string) => string;
}): ArtifactItem[] {
  const byId = new Map<string, ArtifactItem>();
  const item = (document: ArtifactDocument): ArtifactItem => {
    const mine = !!args.userId && document.ownerId === args.userId;
    return {
      documentId: document.documentId,
      name: document.name,
      ownerId: document.ownerId,
      ownerName: args.ownerName(document.ownerId),
      updatedAt: document.updatedAt,
      mine,
    };
  };
  for (const document of args.documents) {
    byId.set(document.documentId, item(document));
  }
  for (const listing of args.gallery) {
    const known = byId.get(listing.documentId) ?? item(listing);
    byId.set(listing.documentId, {
      ...known,
      // The gallery reads the version just saved; the document list can lag.
      updatedAt:
        listing.updatedAt > known.updatedAt
          ? listing.updatedAt
          : known.updatedAt,
      gallery: {
        currentVersion: listing.currentVersion,
        remixCount: listing.remixCount,
      },
    });
  }
  return [...byId.values()].sort((a, b) =>
    b.updatedAt.localeCompare(a.updatedAt)
  );
}

/** Whether `item` belongs on `tab`. */
export function inTab(item: ArtifactItem, tab: ArtifactsTab): boolean {
  if (tab === 'yours') return item.mine;
  if (tab === 'shared') return !item.mine;
  if (tab === 'team') return !!item.gallery;
  return true;
}

/**
 * The artifacts whose name or owner holds every word of `search`, ignoring
 * case; all of them for an empty search.
 */
export function searchArtifacts(
  items: readonly ArtifactItem[],
  search: string
): ArtifactItem[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [...items];
  return items.filter((item) => {
    const text = `${item.name} ${item.ownerName}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}
