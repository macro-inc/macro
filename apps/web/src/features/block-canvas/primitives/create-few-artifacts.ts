import type { GraphicsDocument, GraphicsEditor } from '@macro-inc/graphics';
import { createSignal, onCleanup } from 'solid-js';

/**
 * Up to this many artifacts on a canvas run however small they are on screen,
 * as a design canvas shows every board. Past it, one too small to read shows
 * a tile, so a canvas of hundreds does not start them all at once.
 */
export const FEW_ARTIFACTS = 24;

function hasFewArtifacts(document: GraphicsDocument) {
  let count = 0;
  for (const item of Object.values(document.items)) {
    if (item.type === 'artifact' && ++count > FEW_ARTIFACTS) return false;
  }
  return true;
}

/** Whether the canvas holds few enough artifacts to run them all. */
export function createFewArtifacts(editor: GraphicsEditor) {
  const [few, setFew] = createSignal(hasFewArtifacts(editor.document));
  onCleanup(
    editor.subscribeDocument((document) => setFew(hasFewArtifacts(document)))
  );
  return few;
}
