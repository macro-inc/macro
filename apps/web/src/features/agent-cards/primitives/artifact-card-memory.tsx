import { createContext, type ParentProps, useContext } from 'solid-js';

/** What an artifact's card in a conversation keeps across a remount. */
export type RememberedArtifactCard = {
  /** The page's last reported content height. */
  contentHeight?: number;
  /** The reader hid the page. */
  hidden?: boolean;
};

type ArtifactCardMemory = {
  get(documentId: string): RememberedArtifactCard | undefined;
  set(documentId: string, state: RememberedArtifactCard): void;
};

const ArtifactCardMemoryContext = createContext<ArtifactCardMemory>();

/**
 * Keeps, for one conversation, each artifact card's page height and whether
 * the reader hid it. A virtualized transcript unmounts rows scrolled far
 * away; when one comes back, its card takes the height it had, so the list
 * does not jump while the page loads again, and stays hidden if it was.
 */
export function ArtifactCardMemoryProvider(props: ParentProps) {
  const states = new Map<string, RememberedArtifactCard>();
  const memory: ArtifactCardMemory = {
    get: (documentId) => states.get(documentId),
    set: (documentId, state) => states.set(documentId, state),
  };
  return (
    <ArtifactCardMemoryContext.Provider value={memory}>
      {props.children}
    </ArtifactCardMemoryContext.Provider>
  );
}

/** The conversation's card memory; none outside a provider. */
export function useArtifactCardMemory(): ArtifactCardMemory | undefined {
  return useContext(ArtifactCardMemoryContext);
}
