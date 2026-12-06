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
  type DOMExportOutputMap,
  type LexicalNode,
} from 'lexical';
import type { TranslationTarget } from '../core/translation';
import {
  cleanTranslationHtml,
  countExclusion,
  type ExclusionCounts,
  type TranslationBlock,
} from '../core/translation-html';
import { translationNodeRule } from '../core/translation-nodes';
import { translationBlocks } from '../queries/translate-segments';

function copyNode(source: LexicalNode): LexicalNode {
  const copy = $copyNode(source);
  if ($isElementNode(source) && $isElementNode(copy))
    copy.append(...source.getChildren().map(copyNode));
  return copy;
}

/** All traversal and text conversion belongs to Lexical's HTML exporter/importer. */
export function createTranslationEditor(exclusions: ExclusionCounts) {
  const exports: DOMExportOutputMap = new Map();
  for (const nodeClass of StaticRenderNodeTypes) {
    exports.set(nodeClass, (editor, node) => {
      const rule = translationNodeRule(node);
      if (rule.mode === 'skip' || rule.mode === 'atom') {
        countExclusion(exclusions, rule.id, rule.mode);
        if (rule.mode === 'skip') {
          const element = document.createElement('span');
          element.setAttribute('data-translation-container', '');
          return { element, $getChildNodes: () => [] };
        }
        const element = document.createElement('span');
        element.setAttribute('k', `a${node.getKey()}`);
        element.setAttribute('translate', 'no');
        return { element, $getChildNodes: () => [] };
      }
      if ($isTextNode(node)) {
        let element: HTMLElement | Text = document.createTextNode(
          node.getTextContent()
        );
        const formats = [
          ['bold', 'b'],
          ['italic', 'i'],
          ['strikethrough', 's'],
          ['underline', 'u'],
        ] as const;
        for (const [format, tag] of formats) {
          if (!node.hasFormat(format)) continue;
          const wrapper = document.createElement(tag);
          wrapper.append(element);
          element = wrapper;
        }
        return { element };
      }
      if ($isLinkNode(node)) {
        const element = document.createElement('a');
        element.setAttribute('k', `l${node.getKey()}`);
        return { element };
      }
      if ($isElementNode(node) && node.isInline())
        return { element: document.createDocumentFragment() };
      const normal = node.exportDOM(editor).element;
      const element = document.createElement(
        normal instanceof HTMLElement ? normal.tagName : 'div'
      );
      // Containers retain their descendants, but only their own inline run is sent.
      element.setAttribute('data-translation-container', '');
      if ($isElementNode(node)) {
        element.setAttribute('data-translation-block', node.getKey());
        element.setAttribute('k', `b${node.getKey()}`);
      }
      return { element };
    });
  }
  return createEditor({
    namespace: 'message-translation',
    nodes: StaticRenderNodeTypes,
    onError: (error) => {
      throw error;
    },
    html: {
      export: exports,
      import: {
        span: (element) => {
          const key = element.getAttribute('k');
          if (!key) return null;
          return {
            priority: 4,
            conversion: () => {
              const original = $getNodeByKey(key.slice(1, -6));
              return original ? { node: copyNode(original) } : null;
            },
          };
        },
        a: (element) => {
          const key = element.getAttribute('k');
          if (!key) return null;
          return {
            priority: 4,
            conversion: () => {
              const original = $getNodeByKey(key.slice(1, -6));
              return original ? { node: $copyNode(original) } : null;
            },
          };
        },
      },
    },
  });
}

/** Resolve display citations through the same utility as StaticMarkdown. */
export async function prepareMessageTranslation(
  markdown: string,
  onChange: (state: string | undefined) => void,
  resolveCitations: typeof replaceCitations = replaceCitations
): Promise<TranslationTarget> {
  let resolved = markdown;
  if (markdown.includes('[[')) {
    try {
      resolved = await resolveCitations(markdown);
    } catch {
      // StaticMarkdown keeps its initial parse when citation resolution fails.
      resolved = markdown;
    }
  }
  return messageTranslationTarget(resolved, onChange);
}
/** Parse once on Translate, using the same Markdown conversion as StaticMarkdown. */
export function messageTranslationTarget(
  markdown: string,
  onChange: (state: string | undefined) => void
): TranslationTarget {
  const exclusions: ExclusionCounts = {};
  const editor = createTranslationEditor(exclusions);
  setEditorStateFromMarkdown(editor, markdown, 'internal');
  const original = editor.getEditorState();
  const blocks: TranslationBlock[] = [];
  const groups: {
    nodes: string[];
    parts: { block: TranslationBlock; index?: number }[];
  }[] = [];
  editor.read(() => {
    const dom = new DOMParser().parseFromString(
      $generateHtmlFromNodes(editor),
      'text/html'
    );
    for (const element of dom.querySelectorAll<HTMLElement>(
      '[data-translation-block]'
    )) {
      const owner = $getNodeByKey(
        element.getAttribute('data-translation-block') ?? ''
      );
      if (!$isElementNode(owner)) continue;
      const runs: string[][] = [[]];
      for (const node of owner.getChildren()) {
        const mode = translationNodeRule(node).mode;
        if (
          mode === 'skip' ||
          ($isElementNode(node) && !node.isInline() && mode !== 'atom')
        )
          runs.push([]);
        else runs[runs.length - 1].push(node.getKey());
      }
      const contents: HTMLElement[] = [document.createElement('p')];
      for (const child of element.childNodes) {
        if (
          child instanceof Element &&
          child.hasAttribute('data-translation-container')
        )
          contents.push(document.createElement('p'));
        else contents[contents.length - 1].append(child.cloneNode(true));
      }
      for (const [run, content] of contents.entries()) {
        if (!runs[run]?.length || !/\p{L}/u.test(content.textContent ?? ''))
          continue;
        const parts = translationBlocks(content, `b${groups.length}`).map(
          (block) => ({
            block,
            index: /\p{L}/u.test(
              new DOMParser().parseFromString(block.html, 'text/html').body
                .textContent ?? ''
            )
              ? blocks.push(block) - 1
              : undefined,
          })
        );
        groups.push({ nodes: runs[run], parts });
      }
    }
  });
  const target: TranslationTarget = {
    blocks,
    exclusions,
    apply(translations) {
      editor.setEditorState(original.clone());
      editor.update(
        () => {
          for (const group of groups) {
            if (
              !group.parts.some(
                ({ index }) =>
                  index !== undefined && translations[index] != null
              )
            )
              continue;
            const output: LexicalNode[] = [];
            for (const { block, index } of group.parts) {
              const reply =
                index === undefined ? undefined : translations[index];
              const imported = $generateNodesFromDOM(
                editor,
                cleanTranslationHtml(reply ?? block.html)
              );
              for (const node of imported)
                output.push(
                  ...($isElementNode(node) && !node.isInline()
                    ? node.getChildren()
                    : [node])
                );
            }
            const first = $getNodeByKey(group.nodes[0]);
            if (!first) continue;
            for (const node of output) first.insertBefore(node);
            for (const key of group.nodes) $getNodeByKey(key)?.remove();
          }
        },
        { discrete: true }
      );
      onChange(JSON.stringify(editor.getEditorState().toJSON()));
      return translations.filter((translation) => translation === null).length;
    },
    restore() {
      onChange(undefined);
    },
  };

  return target;
}
