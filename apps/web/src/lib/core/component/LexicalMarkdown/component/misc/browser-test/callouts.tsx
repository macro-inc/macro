import '@app/index.css';
import { macroDarkTheme } from '@app/features/theme/themes/macro-dark';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { onElementConnect } from '@core/util/onElementConnect';
import { createEmptyHistoryState, registerHistory } from '@lexical/history';
import { ListItemNode, ListNode, registerList } from '@lexical/list';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
  type Transformer,
} from '@lexical/markdown';
import { HeadingNode, QuoteNode, registerRichText } from '@lexical/rich-text';
import { mergeRegister } from '@lexical/utils';
import { CalloutNode, EXTERNAL_TRANSFORMERS } from '@macro-inc/lexical-core';
import { createEditor, type LexicalEditor } from 'lexical';
import { createSignal, onCleanup } from 'solid-js';
import { render } from 'solid-js/web';
import { calloutPlugin } from '../../../plugins/callout/calloutPlugin';
import { createAccessoryStore } from '../../../plugins/node-accessory';
import {
  NODE_TRANSFORM,
  nodeTransformPlugin,
} from '../../../plugins/node-transform';
import { theme } from '../../../theme';
import { NodeAccessoryRenderer } from '../../core/NodeAccessoryRenderer';

const params = new URLSearchParams(location.search);
const light = params.get('theme') !== 'dark';
const appTheme = light ? macroLightTheme : macroDarkTheme;
for (const [token, value] of Object.entries(appTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = String(light);

const SOURCE = [
  'Release notes',
  '',
  '> [!WARNING]',
  '> Back up the workspace before you upgrade.',
  '>',
  '> - Export documents',
  '> - Save settings',
  '',
  '> [!TIP]',
  '> Press Enter twice to leave a callout.',
  '',
  '> [!NOTE]',
  '> Callouts store as GitHub alerts.',
  '',
  'Turn me into a callout',
].join('\n');

function usable(editor: LexicalEditor): Transformer[] {
  return EXTERNAL_TRANSFORMERS.filter(
    (transformer) =>
      !('dependencies' in transformer) ||
      transformer.dependencies.every((node) => editor.hasNode(node))
  );
}

function Fixture() {
  const editor = createEditor({
    namespace: 'callouts-fixture',
    nodes: [HeadingNode, QuoteNode, ListNode, ListItemNode, CalloutNode],
    theme,
    onError: (error) => {
      throw error;
    },
  });
  const [accessories, setAccessories] = createAccessoryStore();
  const [editable, setEditable] = createSignal(true);
  const [markdown, setMarkdown] = createSignal('');
  const transformers = usable(editor);

  let unregister = () => {};
  onCleanup(() => {
    unregister();
    editor.setRootElement(null);
  });
  const mountRoot = (root: HTMLDivElement) =>
    onElementConnect(root, () => {
      editor.setRootElement(root);
      unregister = mergeRegister(
        registerRichText(editor),
        registerList(editor),
        registerHistory(editor, createEmptyHistoryState(), 300),
        nodeTransformPlugin()(editor),
        calloutPlugin({ accessories, setAccessories, isEditable: editable })(
          editor
        ),
        editor.registerUpdateListener(({ editorState }) => {
          editorState.read(() =>
            setMarkdown($convertToMarkdownString(transformers))
          );
        }),
        editor.registerEditableListener(setEditable)
      );
      editor.update(() => $convertFromMarkdownString(SOURCE, transformers), {
        discrete: true,
      });
    });

  return (
    <main class="bg-page text-ink h-dvh overflow-y-auto px-6 py-6">
      <div class="mx-auto max-w-3xl">
        <div class="mb-4 flex gap-2 text-sm">
          <button
            type="button"
            class="rounded border border-edge px-2 py-1"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => editor.dispatchCommand(NODE_TRANSFORM, 'callout')}
          >
            Turn into callout
          </button>
          <button
            type="button"
            class="rounded border border-edge px-2 py-1"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => editor.dispatchCommand(NODE_TRANSFORM, 'paragraph')}
          >
            Turn into text
          </button>
          <button
            type="button"
            class="rounded border border-edge px-2 py-1"
            onClick={() => editor.setEditable(!editor.isEditable())}
          >
            Toggle read-only
          </button>
        </div>
        <div class="relative mt-1.5 text-base">
          <div
            ref={mountRoot}
            contentEditable
            role="textbox"
            aria-multiline="true"
            aria-label="Document content"
            class="w-full max-w-full min-h-52 outline-none"
          />
          <NodeAccessoryRenderer editor={editor} store={accessories} />
        </div>
        <pre
          data-testid="markdown"
          class="mt-6 whitespace-pre-wrap text-xs text-ink-muted"
        >
          {markdown()}
        </pre>
      </div>
    </main>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
