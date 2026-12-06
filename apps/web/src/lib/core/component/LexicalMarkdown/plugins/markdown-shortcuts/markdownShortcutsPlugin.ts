import {
  type ElementTransformer,
  registerMarkdownShortcuts,
  type Transformer,
} from '@lexical/markdown';
import { mergeRegister } from '@lexical/utils';
import {
  $createDetailsNode,
  $createDetailsSummaryNode,
  DetailsNode,
  DetailsSummaryNode,
  isConversionOnlyTransformer,
} from '@macro-inc/lexical-core';
import {
  $getSelection,
  $isParagraphNode,
  $isRangeSelection,
  COMMAND_PRIORITY_NORMAL,
  KEY_ENTER_COMMAND,
  type LexicalEditor,
} from 'lexical';
import { $isPageBlock } from '../toggle/toggleSelection';

const TOGGLE_SHORTCUT: ElementTransformer = {
  type: 'element',
  dependencies: [DetailsNode, DetailsSummaryNode],
  regExp: /^>> /,
  export: () => null,
  replace: (parent, children) => {
    if (!$isParagraphNode(parent) || !$isPageBlock(parent)) return false;
    const details = $createDetailsNode(true);
    const summary = $createDetailsSummaryNode().append(...children);
    parent.replace(details);
    details.append(summary);
    summary.selectStart();
  },
};

function getRegExp(transformer: Transformer) {
  const { type } = transformer;
  switch (type) {
    case 'element':
      return transformer.regExp;
    case 'multiline-element':
      return transformer.regExpStart;
    case 'text-format':
    case 'text-match':
      return null;
  }
}

type MarkdownShortcutsPluginProps = {
  transformers: Transformer[];
  triggerOnEnterTransformers: Transformer[];
};

function registerMarkdownShortcutsPlugins(
  editor: LexicalEditor,
  props: MarkdownShortcutsPluginProps
) {
  // Not all editor flavors support all nodes. Filter the available markdown shortcuts
  // to only those with all dependencies available.
  const transformers = [TOGGLE_SHORTCUT, ...props.transformers].filter(
    (transformer) => {
      if (isConversionOnlyTransformer(transformer)) return false;
      if (
        transformer.type === 'element' ||
        transformer.type === 'multiline-element'
      ) {
        const deps = transformer.dependencies;
        return deps.every((dep) => editor.hasNode(dep));
      }
      return true;
    }
  );

  return mergeRegister(
    registerMarkdownShortcuts(editor, transformers),
    editor.registerCommand(
      KEY_ENTER_COMMAND,
      (e) => {
        const selection = $getSelection();
        if (!$isRangeSelection(selection)) return false;
        const anchor = selection.anchor;
        const node = anchor.getNode();
        const textContent = node.getTextContent();

        for (const transformer of props.triggerOnEnterTransformers) {
          const regExp = getRegExp(transformer);
          if (!regExp) continue;

          if (regExp.test(textContent)) {
            const parent = node.getParent();
            if (parent && $isParagraphNode(parent)) {
              if (parent.getFirstChild() !== node) continue;

              const match = textContent.match(regExp); // get the real match, since we care for the coercion here
              if (match) {
                if (transformer.type === 'multiline-element') {
                  transformer.replace(parent, [node], match, null, null, false);
                  node.remove();
                  e?.preventDefault();
                  return true;
                } else if (transformer.type === 'element') {
                  transformer.replace(parent, [node], match, false);
                  node.remove();
                  e?.preventDefault();
                  return true;
                }
              }
            }
          }
        }
        return false;
      },
      COMMAND_PRIORITY_NORMAL
    )
  );
}

export function markdownShortcutsPlugin(props: MarkdownShortcutsPluginProps) {
  return (editor: LexicalEditor) =>
    registerMarkdownShortcutsPlugins(editor, props);
}
