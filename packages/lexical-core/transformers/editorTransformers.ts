import type { Transformer } from '@lexical/markdown';
import { $getEditor } from 'lexical';

/** The transformers usable in this editor: the ones whose nodes it registered. */
export function $editorTransformers(
  transformers: Transformer[]
): Transformer[] {
  const editor = $getEditor();
  return transformers.filter(
    (transformer) =>
      // Text formats declare no dependencies at all.
      !('dependencies' in transformer) ||
      transformer.dependencies.every((dependency) => editor.hasNode(dependency))
  );
}
