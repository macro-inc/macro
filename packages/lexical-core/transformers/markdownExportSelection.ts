import type { ElementTransformer, Transformer } from '@lexical/markdown';
import {
  $getCharacterOffsets,
  $isElementNode,
  type BaseSelection,
  type TextNode,
} from 'lexical';

let activeExport: {
  selection: BaseSelection;
  selectedKeys?: Set<string>;
} | null = null;

/** Supplies the selection to text exporters, whose callbacks only receive the node. */
export function withExportSelection(
  transformers: Transformer[],
  preserve: Transformer
): Transformer[] {
  function withSelection<T>(
    selection: BaseSelection | null | undefined,
    run: () => T
  ) {
    if ((activeExport?.selection ?? null) === (selection ?? null)) return run();
    const previous = activeExport;
    activeExport = selection ? { selection } : null;
    try {
      return run();
    } finally {
      activeExport = previous;
    }
  }

  const fallback: ElementTransformer = {
    dependencies: [],
    export: (node, exportChildren, selection) =>
      $isElementNode(node)
        ? withSelection(selection, () => exportChildren(node))
        : null,
    regExp: /$a/,
    replace: () => false,
    type: 'element',
  };
  return [
    ...transformers.map((transformer): Transformer => {
      if (
        transformer === preserve ||
        (transformer.type !== 'element' &&
          transformer.type !== 'multiline-element') ||
        !transformer.export
      ) {
        return transformer;
      }
      const exportNode = transformer.export;
      const scopedExport: NonNullable<ElementTransformer['export']> = (
        node,
        exportChildren,
        selection
      ) =>
        exportNode(
          node,
          (child) => withSelection(selection, () => exportChildren(child)),
          selection
        );
      return { ...transformer, export: scopedExport };
    }),
    fallback,
  ];
}

export function $readExportText(node: TextNode): string {
  const text = node.getTextContent();
  if (!activeExport) return text;
  const { selection } = activeExport;
  activeExport.selectedKeys ??= new Set(
    selection.getNodes().map((selected) => selected.getKey())
  );
  if (!activeExport.selectedKeys.has(node.getKey())) return '';
  const ends = selection.getStartEndPoints();
  if (!ends || node.isToken() || node.isSegmented()) return text;
  const [anchor, focus] = ends;
  if (node.getKey() !== anchor.key && node.getKey() !== focus.key) return text;
  const [anchorOffset, focusOffset] = $getCharacterOffsets(selection);
  const [first, last, start, end] = selection.isBackward()
    ? [focus, anchor, focusOffset, anchorOffset]
    : [anchor, focus, anchorOffset, focusOffset];
  return text.slice(
    first.key === node.getKey() ? start : 0,
    last.key === node.getKey() ? end : undefined
  );
}
