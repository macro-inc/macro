import { replaceCitations } from '@core/component/LexicalMarkdown/citationsUtils';
import { setEditorStateFromMarkdown } from '@core/component/LexicalMarkdown/utils';
import { $generateHtmlFromNodes, $generateNodesFromDOM } from '@lexical/html';
import { $isLinkNode } from '@lexical/link';
import { StaticRenderNodeTypes } from '@macro-inc/lexical-core';
import {
  $copyNode,
  $getNodeByKey,
  $isElementNode,
  $isTextNode,
  createEditor,
  type DOMExportOutput,
  type DOMExportOutputMap,
  isHTMLElement,
  type LexicalEditor,
  type LexicalNode,
} from 'lexical';
import { fromPromise } from 'neverthrow';
import type { TranslationTarget } from '../core/translation';
import {
  countExclusion,
  type ExclusionCounts,
  hasLetters,
  normalizedHtml,
  normalizedReply,
} from '../core/translation-html';
import { isLeafBlock, translationRule } from '../core/translation-nodes';

function keyedElement(tag: 'span' | 'a', node: LexicalNode) {
  const element = document.createElement(tag);
  element.setAttribute('k', node.getKey());
  return element;
}

/** Key the nodes the reply must refer back to; everything else uses Lexical's own export. */
function exportForTranslation(exclusions: ExclusionCounts) {
  return (editor: LexicalEditor, node: LexicalNode): DOMExportOutput => {
    const rule = translationRule(node);
    if (rule.mode !== 'translate')
      countExclusion(exclusions, rule.id, rule.mode);
    if (rule.mode === 'skip') return { element: null };
    if (rule.mode === 'atom')
      return { element: keyedElement('span', node), $getChildNodes: () => [] };
    if ($isLinkNode(node)) return { element: keyedElement('a', node) };

    const output = node.exportDOM(editor);
    if (isLeafBlock(node) && isHTMLElement(output.element))
      output.element.dataset.block = node.getKey();
    return output;
  };
}

/** Placeholders become their original node again; links keep their original URL. */
function $importKeyed(element: HTMLElement) {
  const original = $getNodeByKey(element.getAttribute('k') ?? '');
  if (!original || element.localName === 'span') return { node: original };
  return { node: $copyNode(original) };
}

/** Lexical imports `<s>` only; replies may name strikethrough `del` or `strike`. */
const strikethroughImport = () => ({
  priority: 4 as const,
  conversion: () => ({
    node: null,
    forChild: (child: LexicalNode) => {
      if ($isTextNode(child) && !child.hasFormat('strikethrough'))
        child.toggleFormat('strikethrough');
      return child;
    },
  }),
});

function createTranslationEditor(exclusions: ExclusionCounts) {
  const exportForNode = exportForTranslation(exclusions);
  const exports: DOMExportOutputMap = new Map(
    StaticRenderNodeTypes.map((nodeClass) => [nodeClass, exportForNode])
  );
  const keyedImport = () => ({
    priority: 4 as const,
    conversion: $importKeyed,
  });
  return createEditor({
    namespace: 'message-translation',
    nodes: StaticRenderNodeTypes,
    onError: (error) => {
      throw error;
    },
    html: {
      export: exports,
      import: {
        span: keyedImport,
        a: keyedImport,
        del: strikethroughImport,
        strike: strikethroughImport,
      },
    },
  });
}

/** Lexical collapses imported whitespace unless the text sits in a pre-wrap ancestor. */
function replyDocument(html: string) {
  const doc = document.implementation.createHTMLDocument('');
  doc.body.style.whiteSpace = 'pre-wrap';
  doc.body.append(...normalizedReply(html, doc));
  return doc;
}

/** Parse once on Translate with StaticMarkdown's Markdown conversion and citation resolution. */
export async function prepareMessageTranslation(
  markdown: string,
  onChange: (state: string | undefined) => void,
  resolveCitations: typeof replaceCitations = replaceCitations
): Promise<TranslationTarget> {
  if (!markdown.includes('[['))
    return messageTranslationTarget(markdown, onChange);
  // StaticMarkdown keeps its initial parse when citation resolution fails.
  const resolved = await fromPromise(
    resolveCitations(markdown),
    () => markdown
  );
  return messageTranslationTarget(resolved.unwrapOr(markdown), onChange);
}

export function messageTranslationTarget(
  markdown: string,
  onChange: (state: string | undefined) => void
): TranslationTarget {
  const exclusions: ExclusionCounts = {};
  const editor = createTranslationEditor(exclusions);
  setEditorStateFromMarkdown(editor, markdown, 'internal');
  const original = editor.getEditorState();

  const html = editor.read(() => $generateHtmlFromNodes(editor));
  const exported = new DOMParser().parseFromString(html, 'text/html');
  const leaves = [...exported.querySelectorAll<HTMLElement>('[data-block]')]
    .filter((leaf) => hasLetters(leaf.textContent))
    .map((leaf) => ({
      key: leaf.dataset.block ?? '',
      html: normalizedHtml(leaf),
    }));

  return {
    blocks: leaves.map((leaf) => leaf.html),
    exclusions,
    apply(translations) {
      editor.setEditorState(original.clone());
      editor.update(
        () => {
          for (const [index, translation] of translations.entries()) {
            const block = $getNodeByKey(leaves[index].key);
            if (translation === null || !$isElementNode(block)) continue;
            const nodes = $generateNodesFromDOM(
              editor,
              replyDocument(translation)
            );
            block.clear().append(...nodes);
          }
        },
        { discrete: true }
      );
      onChange(JSON.stringify(editor.getEditorState().toJSON()));
    },
    restore() {
      onChange(undefined);
    },
  };
}
