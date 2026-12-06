import { $generateNodesFromDOM } from '@lexical/html';
import { $isLinkNode } from '@lexical/link';
import { StaticRenderNodeTypes } from '@macro-inc/lexical-core';
import {
  $copyNode,
  $getNodeByKey,
  $getRoot,
  $isElementNode,
  $isTextNode,
  createEditor,
  type EditorState,
  type ElementNode,
  type LexicalNode,
} from 'lexical';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import {
  blockHtml,
  countExclusion,
  type ExclusionCounts,
  type FormatTag,
  type InlineSpan,
  planBlocks,
  readBlock,
} from '../core/blocks';
import { lexicalExclusionRules } from '../core/lexical-exclusions';
import type { TranslationTarget } from '../core/translation';

/** The source editor is immutable; all imports and replacements happen in a static copy. */
export function createMarkdownTranslationTarget(
  state: Accessor<EditorState | null | undefined>
) {
  const snapshot = createMemo(() => {
    const original = state();
    if (!original) return;
    const [translatedState, setTranslatedState] = createSignal<string>();
    const groups: { owner: string; nodes: string[]; spans: InlineSpan[] }[] =
      [];
    const exclusions: ExclusionCounts = {};
    original.read(() => {
      const encode = (node: LexicalNode): InlineSpan[] => {
        const rule = lexicalExclusionRules.find((rule) => rule.match(node));
        if (rule) countExclusion(exclusions, rule.id, rule.mode);
        if (
          rule ||
          $isLinkNode(node) ||
          (!$isElementNode(node) && !$isTextNode(node))
        ) {
          const key = node.getKey();
          return [
            {
              type: 'key',
              key,
              atom: !$isLinkNode(node),
              children: $isLinkNode(node)
                ? node.getChildren().flatMap(encode)
                : [],
            },
          ];
        }
        if ($isTextNode(node)) {
          let spans: InlineSpan[] = [
            { type: 'text', text: node.getTextContent() },
          ];
          const formats: [Parameters<typeof node.hasFormat>[0], FormatTag][] = [
            ['bold', 'b'],
            ['italic', 'i'],
            ['strikethrough', 's'],
            ['underline', 'u'],
          ];
          for (const [format, tag] of formats)
            if (node.hasFormat(format))
              spans = [{ type: 'format', tag, children: spans }];
          return spans;
        }
        return node.getChildren().flatMap(encode);
      };
      const visit = (owner: ElementNode) => {
        let nodes: LexicalNode[] = [];
        const flush = () => {
          if (!nodes.length) return;
          groups.push({
            owner: owner.getKey(),
            nodes: nodes.map((node) => node.getKey()),
            spans: nodes.flatMap(encode),
          });
          nodes = [];
        };
        for (const node of owner.getChildren()) {
          const rule = lexicalExclusionRules.find((rule) => rule.match(node));
          if (rule?.mode === 'skip') {
            flush();
            countExclusion(exclusions, rule.id, rule.mode);
          } else if ($isElementNode(node) && !node.isInline()) {
            flush();
            visit(node);
          } else nodes.push(node);
        }
        flush();
      };
      visit($getRoot());
    });
    const plan = planBlocks(groups.map(({ spans }) => spans));
    const editor = createEditor({
      namespace: 'message-translation',
      nodes: StaticRenderNodeTypes,
      onError: (error) => {
        throw error;
      },
      html: {
        import: {
          span: (element) => {
            const key = element.getAttribute('k');
            if (!key || !plan.origins.has(key)) return null;
            return {
              priority: 4,
              conversion: () => {
                const node = $getNodeByKey(plan.origins.get(key) ?? '');
                if (!node) return null;
                const copy = (source: LexicalNode): LexicalNode => {
                  const cloned = $copyNode(source);
                  if ($isElementNode(source) && $isElementNode(cloned))
                    cloned.append(...source.getChildren().map(copy));
                  return cloned;
                };
                return { node: copy(node) };
              },
            };
          },
          a: (element) => {
            const key = element.getAttribute('k');
            if (!key || !plan.origins.has(key)) return null;
            return {
              priority: 4,
              conversion: () => {
                const source = $getNodeByKey(plan.origins.get(key) ?? '');
                if (!$isLinkNode(source)) return null;
                return { node: $copyNode(source) };
              },
            };
          },
        },
      },
    });
    const target: TranslationTarget = {
      blocks: plan.blocks,
      exclusions,
      apply(translations) {
        let failed = 0;
        editor.setEditorState(original.clone());
        editor.update(
          () => {
            const output = groups.map(() => [] as LexicalNode[]);
            const changed = new Set<number>();
            for (const { block, group, requestIndex } of plan.parts) {
              const reply =
                requestIndex === undefined
                  ? undefined
                  : translations[requestIndex];
              let spans =
                reply === undefined ? undefined : readBlock(reply, block);
              if (reply !== undefined && !spans) failed += 1;
              if (reply !== undefined && spans) changed.add(group);
              spans ??= readBlock(block.html, block) ?? [];
              const clean = new DOMParser().parseFromString(
                blockHtml(block.key, spans),
                'text/html'
              );
              const generated = $generateNodesFromDOM(editor, clean);
              for (const node of generated)
                output[group].push(
                  ...($isElementNode(node) ? node.getChildren() : [node])
                );
            }
            for (const [index, group] of groups.entries()) {
              if (!changed.has(index)) continue;
              const owner = $getNodeByKey(group.owner);
              if (!$isElementNode(owner)) continue;
              const first = $getNodeByKey(group.nodes[0]);
              if (!first) continue;
              for (const node of output[index]) first.insertBefore(node);
              for (const key of group.nodes) $getNodeByKey(key)?.remove();
            }
          },
          { discrete: true }
        );
        setTranslatedState(JSON.stringify(editor.getEditorState().toJSON()));
        return failed;
      },
      restore() {
        setTranslatedState(undefined);
      },
    };
    return { target, translatedState };
  });
  return {
    target: () => snapshot()?.target,
    translatedState: () => snapshot()?.translatedState(),
  };
}
