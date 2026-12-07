import { $findMatchingParent } from '@lexical/utils';
import {
  $applyNodeReplacement,
  $createParagraphNode,
  type DOMConversionMap,
  type DOMExportOutput,
  type EditorConfig,
  ElementNode,
  type LexicalNode,
  type LexicalUpdateJSON,
  type NodeKey,
  type RangeSelection,
  type SerializedElementNode,
  type Spread,
  setDOMUnmanaged,
} from 'lexical';

export const DETAILS_CHEVRON_CLASS = 'md-toggle-chevron';

export type SerializedDetailsNode = Spread<
  { open: boolean },
  SerializedElementNode
>;

/**
 * A toggle block stored as a `<details>` section. Its first child is a
 * {@link DetailsSummaryNode} and the following children form its body.
 */
export class DetailsNode extends ElementNode {
  __open: boolean;

  static getType(): string {
    return 'details';
  }

  static clone(node: DetailsNode): DetailsNode {
    return new DetailsNode(node.__open, node.__key);
  }

  constructor(open = false, key?: NodeKey) {
    super(key);
    this.__open = open;
  }

  static importJSON(serialized: SerializedDetailsNode): DetailsNode {
    return $createDetailsNode().updateFromJSON(serialized);
  }

  updateFromJSON(serialized: LexicalUpdateJSON<SerializedDetailsNode>): this {
    return super.updateFromJSON(serialized).setOpen(serialized.open === true);
  }

  exportJSON(): SerializedDetailsNode {
    return {
      ...super.exportJSON(),
      type: DetailsNode.getType(),
      version: 1,
      open: this.isOpen(),
    };
  }

  isOpen(): boolean {
    return this.getLatest().__open;
  }

  setOpen(open: boolean): this {
    if (this.isOpen() === open) return this;
    const writable = this.getWritable();
    writable.__open = open;
    return writable;
  }

  toggleOpen(): this {
    return this.setOpen(!this.isOpen());
  }

  isInline(): false {
    return false;
  }

  canIndent(): false {
    return false;
  }

  createDOM(config: EditorConfig): HTMLElement {
    const element = document.createElement('div');
    const className = config.theme.details;
    element.className = typeof className === 'string' ? className : 'md-toggle';
    element.dataset.open = String(this.__open);
    const chevron = document.createElement('span');
    chevron.className = DETAILS_CHEVRON_CLASS;
    chevron.contentEditable = 'false';
    setDOMUnmanaged(chevron);
    element.append(chevron);
    return element;
  }

  updateDOM(prevNode: DetailsNode, dom: HTMLElement): boolean {
    if (prevNode.__open !== this.__open) {
      dom.dataset.open = String(this.__open);
    }
    return false;
  }

  getDOMSlot(element: HTMLElement) {
    const slot = super.getDOMSlot(element);
    const chevron = element.querySelector(`:scope > .${DETAILS_CHEVRON_CLASS}`);
    return chevron ? slot.withAfter(chevron) : slot;
  }

  static importDOM(): DOMConversionMap {
    return {
      details: () => ({
        conversion: (element: HTMLElement) => ({
          node: $createDetailsNode(element.hasAttribute('open')),
        }),
        priority: 1,
      }),
    };
  }

  exportDOM(): DOMExportOutput {
    const element = document.createElement('details');
    element.open = this.__open;
    return { element };
  }
}

/** The always-visible `<summary>` line of a {@link DetailsNode}. */
export class DetailsSummaryNode extends ElementNode {
  static getType(): string {
    return 'details-summary';
  }

  static clone(node: DetailsSummaryNode): DetailsSummaryNode {
    return new DetailsSummaryNode(node.__key);
  }

  static importJSON(serialized: SerializedElementNode): DetailsSummaryNode {
    return $createDetailsSummaryNode().updateFromJSON(serialized);
  }

  exportJSON(): SerializedElementNode {
    return {
      ...super.exportJSON(),
      type: DetailsSummaryNode.getType(),
      version: 1,
    };
  }

  isInline(): false {
    return false;
  }

  canIndent(): false {
    return false;
  }

  createDOM(): HTMLElement {
    const element = document.createElement('div');
    element.className = 'md-toggle-summary';
    return element;
  }

  updateDOM(): boolean {
    return false;
  }

  insertNewAfter(
    _selection: RangeSelection,
    restoreSelection = true
  ): ElementNode {
    const details = this.getParent();
    if ($isDetailsNode(details) && !details.isOpen()) {
      const next = $createDetailsNode(true);
      const summary = $createDetailsSummaryNode();
      next.append(summary);
      details.insertAfter(next, false);
      if (restoreSelection) summary.selectStart();
      return summary;
    }
    const paragraph = $createParagraphNode();
    paragraph.setDirection(this.getDirection());
    this.insertAfter(paragraph, restoreSelection);
    return paragraph;
  }

  static importDOM(): DOMConversionMap {
    return {
      summary: () => ({
        conversion: () => ({ node: $createDetailsSummaryNode() }),
        priority: 1,
      }),
    };
  }

  exportDOM(): DOMExportOutput {
    return { element: document.createElement('summary') };
  }
}

export function $createDetailsNode(open = false): DetailsNode {
  return $applyNodeReplacement(new DetailsNode(open));
}

export function $isDetailsNode(
  node: LexicalNode | null | undefined
): node is DetailsNode {
  return node instanceof DetailsNode;
}

export function $createDetailsSummaryNode(): DetailsSummaryNode {
  return $applyNodeReplacement(new DetailsSummaryNode());
}

export function $isDetailsSummaryNode(
  node: LexicalNode | null | undefined
): node is DetailsSummaryNode {
  return node instanceof DetailsSummaryNode;
}

export function $normalizeDetailsChildren(details: DetailsNode): void {
  const first = details.getFirstChild();
  if ($isDetailsSummaryNode(first)) return;
  const summary = $createDetailsSummaryNode();
  if (first) first.insertBefore(summary);
  else details.append(summary);
}

export function $normalizeDetailsSummary(summary: DetailsSummaryNode): void {
  const parent = summary.getParent();
  let previous: LexicalNode = summary;
  for (const child of summary.getChildren()) {
    if (child.isInline()) continue;
    previous.insertAfter(child);
    previous = child;
  }
  if (!$isDetailsNode(parent) || summary.getPreviousSibling()) {
    summary.replace($createParagraphNode(), true);
  }
}

/** Enter uses Lexical's inline split, including text inside links and marks. */
export function $insertAfterDetailsSummary(selection: RangeSelection): boolean {
  const summary = $findMatchingParent(
    selection.anchor.getNode(),
    $isDetailsSummaryNode
  );
  if (!summary) return false;
  const focus = selection.focus.getNode();
  if (!summary.is(focus) && !summary.isParentOf(focus)) {
    return false;
  }
  selection.insertParagraph();
  return true;
}

/** Intercept Backspace before Lexical merges the title into the previous block. */
export function $unwrapDetailsOnBackspace(selection: RangeSelection): boolean {
  if (!selection.isCollapsed() || selection.anchor.offset !== 0) return false;
  const anchor = selection.anchor.getNode();
  const summary = $findMatchingParent(anchor, $isDetailsSummaryNode);
  if (!summary) return false;
  if (!anchor.is(summary) && !anchor.is(summary.getFirstDescendant()))
    return false;
  const details = summary.getParent();
  if (!$isDetailsNode(details)) return false;

  const paragraph = $createParagraphNode();
  paragraph.setDirection(summary.getDirection());
  details.insertBefore(paragraph);
  paragraph.append(...summary.getChildren());
  let previous: LexicalNode = paragraph;
  for (const block of summary.getNextSiblings()) {
    previous.insertAfter(block);
    previous = block;
  }
  details.remove();
  paragraph.selectStart();
  return true;
}

/** Closed toggles hiding the given node, from innermost to outermost. */
export function $closedDetailsAncestors(node: LexicalNode): DetailsNode[] {
  const closed: DetailsNode[] = [];
  let child = node;
  for (let parent = child.getParent(); parent; parent = child.getParent()) {
    if (
      $isDetailsNode(parent) &&
      !$isDetailsSummaryNode(child) &&
      !parent.isOpen()
    ) {
      closed.push(parent);
    }
    child = parent;
  }
  return closed;
}

/** Opens every toggle hiding the given node and leaves visible titles alone. */
export function $revealInDetails(node: LexicalNode): boolean {
  const closed = $closedDetailsAncestors(node);
  for (const details of closed) details.setOpen(true);
  return closed.length > 0;
}
