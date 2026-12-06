import { $isListNode } from '@lexical/list';
import { $isHeadingNode, $isQuoteNode } from '@lexical/rich-text';
import { $findMatchingParent } from '@lexical/utils';
import {
  $applyNodeReplacement,
  $createParagraphNode,
  $isParagraphNode,
  $isRootNode,
  type DOMConversionMap,
  type DOMExportOutput,
  type EditorConfig,
  ElementNode,
  type LexicalNode,
  type LexicalUpdateJSON,
  type NodeKey,
  type ParagraphNode,
  type RangeSelection,
  type SerializedElementNode,
  type Spread,
  setDOMUnmanaged,
} from 'lexical';

/** The tones a callout can take, in menu order. Info is the default. */
export const CALLOUT_TONES = ['info', 'warning', 'success'] as const;

export type CalloutTone = (typeof CALLOUT_TONES)[number];

export const DEFAULT_CALLOUT_TONE: CalloutTone = 'info';

/** The non-Lexical mount that holds a callout's leading icon. */
export const CALLOUT_ICON_CLASS = 'md-callout-icon';

export type SerializedCalloutNode = Spread<
  { tone: CalloutTone },
  SerializedElementNode
>;

export function isCalloutTone(value: unknown): value is CalloutTone {
  return CALLOUT_TONES.includes(value as CalloutTone);
}

function parseTone(value: unknown): CalloutTone {
  return isCalloutTone(value) ? value : DEFAULT_CALLOUT_TONE;
}

/**
 * A tinted note block with a leading icon. Its children are blocks
 * (paragraphs and lists). Markdown stores it as a GitHub alert, so editors
 * that don't know it read a plain quote.
 *
 * The icon is a non-Lexical mount placed before the managed children through
 * `getDOMSlot`; the app portals its tone menu into it.
 */
export class CalloutNode extends ElementNode {
  __tone: CalloutTone;

  static getType(): string {
    return 'callout';
  }

  static clone(node: CalloutNode): CalloutNode {
    return new CalloutNode(node.__tone, node.__key);
  }

  constructor(tone: CalloutTone = DEFAULT_CALLOUT_TONE, key?: NodeKey) {
    super(key);
    this.__tone = parseTone(tone);
  }

  static importJSON(serialized: SerializedCalloutNode): CalloutNode {
    return $createCalloutNode().updateFromJSON(serialized);
  }

  updateFromJSON(serialized: LexicalUpdateJSON<SerializedCalloutNode>): this {
    return super.updateFromJSON(serialized).setTone(parseTone(serialized.tone));
  }

  exportJSON(): SerializedCalloutNode {
    return {
      ...super.exportJSON(),
      type: CalloutNode.getType(),
      version: 1,
      tone: this.getTone(),
    };
  }

  getTone(): CalloutTone {
    return this.getLatest().__tone;
  }

  setTone(tone: CalloutTone): this {
    if (this.getLatest().__tone === tone) return this;
    const writable = this.getWritable();
    writable.__tone = tone;
    return writable;
  }

  isInline(): false {
    return false;
  }

  canBeEmpty(): false {
    return false;
  }

  canIndent(): false {
    return false;
  }

  /** Backspace at the start of a callout turns it back into its blocks. */
  collapseAtStart(_selection: RangeSelection): true {
    for (const child of this.getChildren()) this.insertBefore(child);
    this.remove();
    return true;
  }

  createDOM(config: EditorConfig): HTMLElement {
    const element = document.createElement('div');
    const className = config.theme.callout;
    element.className = typeof className === 'string' ? className : '';
    element.classList.add('md-callout');
    element.dataset.tone = this.__tone;
    const icon = document.createElement('span');
    icon.className = CALLOUT_ICON_CLASS;
    icon.contentEditable = 'false';
    setDOMUnmanaged(icon);
    element.insertBefore(icon, element.firstChild);
    return element;
  }

  updateDOM(prevNode: CalloutNode, dom: HTMLElement): boolean {
    if (prevNode.__tone !== this.__tone) dom.dataset.tone = this.__tone;
    return false;
  }

  getDOMSlot(element: HTMLElement) {
    const slot = super.getDOMSlot(element);
    const icon = element.querySelector(`:scope > .${CALLOUT_ICON_CLASS}`);
    return icon ? slot.withAfter(icon) : slot;
  }

  static importDOM(): DOMConversionMap {
    return {
      div: (element: HTMLElement) => {
        if (!element.hasAttribute('data-callout')) return null;
        return {
          conversion: (dom: HTMLElement) => ({
            node: $createCalloutNode(
              parseTone(dom.getAttribute('data-callout'))
            ),
          }),
          priority: 2,
        };
      },
    };
  }

  exportDOM(): DOMExportOutput {
    const element = document.createElement('div');
    element.setAttribute('data-callout', this.__tone);
    return { element };
  }
}

export function $createCalloutNode(
  tone: CalloutTone = DEFAULT_CALLOUT_TONE
): CalloutNode {
  return $applyNodeReplacement(new CalloutNode(tone));
}

export function $isCalloutNode(
  node: LexicalNode | null | undefined
): node is CalloutNode {
  return node instanceof CalloutNode;
}

/** Blocks a callout may hold: paragraphs and lists (checklists included). */
export function $isCalloutChild(node: LexicalNode): boolean {
  return $isParagraphNode(node) || $isListNode(node);
}

/**
 * Moves the children `isOutside` picks out of the callout, in place: the
 * callout splits around them into callouts of the same tone, so every block
 * keeps its order. A callout left empty is removed.
 */
function $splitCallout(
  callout: CalloutNode,
  isOutside: (child: LexicalNode) => boolean
): void {
  let current: CalloutNode | null = callout;
  let last: LexicalNode = callout;
  for (const child of callout.getChildren()) {
    if (isOutside(child)) {
      last.insertAfter(child);
      last = child;
      current = null;
      continue;
    }
    if (!current) {
      current = $createCalloutNode(callout.getTone());
      last.insertAfter(current);
      last = current;
    }
    if (current !== callout) current.append(child);
  }
  if (callout.isEmpty()) callout.remove();
}

/** Whether {@link $normalizeCalloutChildren} would change the callout. */
export function $calloutNeedsNormalizing(callout: CalloutNode): boolean {
  const children = callout.getChildren();
  return children.length === 0 || !children.every($isCalloutChild);
}

/**
 * Keeps a callout to paragraphs and lists. Inline runs are wrapped in a
 * paragraph; any other block (a callout, table, database, heading…) moves out
 * in place. An empty callout gets an empty paragraph.
 */
export function $normalizeCalloutChildren(callout: CalloutNode): void {
  if (!$calloutNeedsNormalizing(callout)) return;
  const children = callout.getChildren();
  if (children.length === 0) {
    callout.append($createParagraphNode());
    return;
  }
  let inlineRun: ParagraphNode | null = null;
  for (const child of children) {
    if (!child.isInline()) {
      inlineRun = null;
      continue;
    }
    if (!inlineRun) {
      inlineRun = $createParagraphNode();
      child.insertBefore(inlineRun);
    }
    inlineRun.append(child);
  }
  $splitCallout(callout, (child) => !$isCalloutChild(child));
}

/**
 * Wraps page-level blocks in one callout placed where the first was. Headings
 * and quotes become paragraphs, a callout among them gives up its blocks, and
 * blocks a callout can't hold stay outside it, in order. Blocks in a table
 * cell or another nested container aren't wrapped: tables keep no callouts.
 * Returns the callout holding the first wrapped block, if any.
 */
export function $wrapInCallout(
  blocks: LexicalNode[],
  tone: CalloutTone = DEFAULT_CALLOUT_TONE
): CalloutNode | null {
  const targets = blocks.filter((block) => block.isAttached());
  if (targets.length === 0) return null;
  if (!targets.every((block) => $isRootNode(block.getParent()))) return null;
  if (targets.every($isCalloutNode)) return targets[0];
  const callout = $createCalloutNode(tone);
  targets[0].insertBefore(callout);
  for (const block of targets) {
    if ($isCalloutNode(block)) {
      callout.append(...block.getChildren());
      block.remove();
      continue;
    }
    if ($isHeadingNode(block) || $isQuoteNode(block)) {
      const paragraph = block.replace($createParagraphNode(), true);
      callout.append(paragraph);
      continue;
    }
    callout.append(block);
  }
  const first = callout.getFirstChild();
  $normalizeCalloutChildren(callout);
  const holder = first?.getParent();
  return $isCalloutNode(holder) ? holder : null;
}

/** Moves blocks out of the callouts that hold them, splitting each in place. */
export function $liftOutOfCallouts(blocks: LexicalNode[]): void {
  const keys = new Set(blocks.map((block) => block.getKey()));
  const callouts = new Map<NodeKey, CalloutNode>();
  for (const block of blocks) {
    const parent = block.getParent();
    if ($isCalloutNode(parent)) callouts.set(parent.getKey(), parent);
  }
  for (const callout of callouts.values()) {
    $splitCallout(callout, (child) => keys.has(child.getKey()));
  }
}

/**
 * Backspace at the very start of a callout's first paragraph unwraps the
 * callout. Lexical's own deletion would instead merge that line into the
 * block before the callout. Returns whether it handled the key.
 */
export function $unwrapCalloutOnBackspace(selection: RangeSelection): boolean {
  if (!selection.isCollapsed() || selection.anchor.offset !== 0) return false;
  const anchor = selection.anchor.getNode();
  // The caret may sit in a link or other inline element that starts the line.
  const paragraph = $findMatchingParent(anchor, $isParagraphNode);
  if (!$isParagraphNode(paragraph)) return false;
  if (!anchor.is(paragraph) && !anchor.is(paragraph.getFirstDescendant())) {
    return false;
  }
  const callout = paragraph.getParent();
  if (!$isCalloutNode(callout) || paragraph.getPreviousSibling() !== null) {
    return false;
  }
  return callout.collapseAtStart(selection);
}

/**
 * Enter in a callout's empty last paragraph moves that paragraph out below
 * the callout, so the writer leaves it. Returns whether it handled the key.
 */
export function $exitCalloutOnEnter(selection: RangeSelection): boolean {
  if (!selection.isCollapsed()) return false;
  const anchor = selection.anchor.getNode();
  const paragraph = $isParagraphNode(anchor) ? anchor : anchor.getParent();
  if (!$isParagraphNode(paragraph) || !paragraph.isEmpty()) return false;
  const callout = paragraph.getParent();
  if (!$isCalloutNode(callout) || callout.getChildrenSize() < 2) return false;
  if (paragraph.getNextSibling() !== null) return false;
  callout.insertAfter(paragraph);
  paragraph.selectStart();
  return true;
}
