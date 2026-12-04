import { $dfsIterator, $findMatchingParent } from '@lexical/utils';
import { $isSearchMatchNode } from '@macro-inc/lexical-core/nodes/SearchMatchNode';
import {
  $isElementNode,
  $isLineBreakNode,
  $isTextNode,
  type EditorState,
  type ElementNode,
  type LexicalEditor,
  type LexicalNode,
} from 'lexical';

/**
 * What a one-line row shows of a search hit: it starts near the first match
 * when the match is further in than the row has room for, and centres the
 * match, as windowSearchMatch does for plain-text snippets. Lines before the
 * match's go. Text, link text included, is cut at the next word, or where the
 * budget falls when no word starts before the match, as windowSearchMatch
 * cuts; mentions and other inline nodes go whole, so no markup shows raw.
 * Returns `state` itself when nothing needs to go.
 * @param chars Half the row's width in characters (useCharacterCount).
 */
export function windowToFirstSearchMatch(
  editor: LexicalEditor,
  state: EditorState,
  chars: number
): EditorState {
  let changed = false;
  editor.setEditorState(state);
  editor.update(
    () => {
      changed = $windowToFirstSearchMatch(chars);
    },
    { discrete: true, tag: 'window-to-search-match' }
  );
  return changed ? editor.getEditorState() : state;
}

function $windowToFirstSearchMatch(chars: number): boolean {
  const match = $firstSearchMatch();
  if (!match) return false;
  const block = match.getTopLevelElementOrThrow();
  if (!$isElementNode(block)) return false;

  const { before, changed: droppedLines } = $dropEarlierLines(match, block);
  const droppedText = $dropToBudget(before, match, block, chars);
  const changed = droppedLines || droppedText;

  const first = block.getFirstDescendant();
  if (changed && $isTextNode(first)) {
    const text = first.getTextContent().trimStart();
    if (text) first.setTextContent(text);
    else $removeWithEmptyParents(first, block);
  }
  return changed;
}

function $firstSearchMatch(): LexicalNode | undefined {
  for (const { node } of $dfsIterator()) {
    if ($isSearchMatchNode(node)) return node;
  }
  return undefined;
}

/** Removes the blocks, list items and line breaks before the match's line.
 * Returns the leaves left before the match on its line. */
function $dropEarlierLines(
  match: LexicalNode,
  block: ElementNode
): { before: LexicalNode[]; changed: boolean } {
  const line =
    $findMatchingParent(
      match,
      (node) => $isElementNode(node) && !node.isInline()
    ) ?? block;
  const earlier = block.getPreviousSiblings();
  const gone: LexicalNode[] = [];
  let before: LexicalNode[] = [];
  for (const { node } of $dfsIterator(block)) {
    if (node.is(match)) break;
    if ($isElementNode(node)) continue;
    if ($isLineBreakNode(node) || !line.isParentOf(node)) {
      gone.push(...before, node);
      before = [];
    } else {
      before.push(node);
    }
  }
  for (const node of earlier) node.remove();
  for (const node of gone) $removeWithEmptyParents(node, block);
  return { before, changed: earlier.length > 0 || gone.length > 0 };
}

/** Drops text from the start of `before` until the match sits in the middle
 * of what the row holds. */
function $dropToBudget(
  before: LexicalNode[],
  match: LexicalNode,
  block: ElementNode,
  chars: number
): boolean {
  const visibleBefore = before.reduce(
    (size, node) => size + node.getTextContentSize(),
    0
  );
  // useCharacterCount counts 6px characters; a row of text-sm holds about a
  // quarter fewer.
  const fits = Math.floor((chars * 2 * 3) / 4);
  const matchSize = match.getTextContentSize();
  if (visibleBefore + matchSize <= fits) return false;

  let changed = false;
  let drop = visibleBefore - Math.max(0, Math.floor((fits - matchSize) / 2));
  for (const [index, node] of before.entries()) {
    if (drop <= 0) break;
    changed = true;
    const size = node.getTextContentSize();
    if (size <= drop || !$isTextNode(node)) {
      $removeWithEmptyParents(node, block);
      drop -= size;
      continue;
    }
    const text = node.getTextContent();
    const kept = keptFromWord(text, drop);
    if (kept === undefined && $wordStartsIn(before.slice(index + 1))) {
      $removeWithEmptyParents(node, block);
      drop = 1;
      continue;
    }
    if (kept === '') $removeWithEmptyParents(node, block);
    else node.setTextContent(kept ?? text.slice(drop));
    drop = 0;
  }
  return changed;
}

/** `text` without its first `drop` characters, starting at a word: the rest
 * of a word the cut falls in goes too. Undefined when no word starts after
 * the cut. */
function keptFromWord(text: string, drop: number): string | undefined {
  if (/\s/.test(text[drop - 1])) return text.slice(drop);
  const space = text.slice(drop).search(/\s/);
  return space === -1 ? undefined : text.slice(drop + space + 1);
}

function $wordStartsIn(nodes: LexicalNode[]): boolean {
  return nodes.some(
    (node) => $isTextNode(node) && /\s/.test(node.getTextContent())
  );
}

/** Removes `node` and the ancestors it leaves empty, up to `block`. */
function $removeWithEmptyParents(node: LexicalNode, block: ElementNode) {
  let parent = node.getParent();
  node.remove(true);
  while (parent && !parent.is(block) && parent.isEmpty()) {
    const next: ElementNode | null = parent.getParent();
    parent.remove(true);
    parent = next;
  }
}
