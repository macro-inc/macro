import '@app/index.css';
import { macroDarkTheme } from '@app/features/theme/themes/macro-dark';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { onElementConnect } from '@core/util/onElementConnect';
import { createEmptyHistoryState, registerHistory } from '@lexical/history';
import { ListItemNode, ListNode, registerList } from '@lexical/list';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
} from '@lexical/markdown';
import { HeadingNode, QuoteNode, registerRichText } from '@lexical/rich-text';
import { mergeRegister } from '@lexical/utils';
import {
  DetailsNode,
  DetailsSummaryNode,
  EXTERNAL_TRANSFORMERS,
  type ImageDecoratorProps,
  ImageNode,
  setDecorator,
} from '@macro-inc/lexical-core';
import { createEditor } from 'lexical';
import { createSignal, onCleanup } from 'solid-js';
import { render } from 'solid-js/web';
import { markdownShortcutsPlugin } from '../../../plugins/markdown-shortcuts/markdownShortcutsPlugin';
import { createAccessoryStore } from '../../../plugins/node-accessory';
import {
  NODE_TRANSFORM,
  nodeTransformPlugin,
} from '../../../plugins/node-transform';
import { togglePlugin } from '../../../plugins/toggle/togglePlugin';
import { theme } from '../../../theme';
import { DecoratorRenderer } from '../../core/DecoratorRenderer';
import { NodeAccessoryRenderer } from '../../core/NodeAccessoryRenderer';

const light = new URLSearchParams(location.search).get('theme') !== 'dark';
const appTheme = light ? macroLightTheme : macroDarkTheme;
for (const [token, value] of Object.entries(appTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = String(light);

const SOURCE = `# Release notes

<details open>
<summary>Project checklist</summary>

Review the proposed changes.

- Verify the layout
- Record the walkthrough

![Preview](/logo192.png)

</details>

<details>
<summary>Previous release</summary>

Archived notes.

</details>

Draft title

Draft body`;

setDecorator<ImageDecoratorProps>(ImageNode, (props) => (
  <img src={props.url} alt={props.alt} width="80" height="80" />
));

function Fixture() {
  const editor = createEditor({
    namespace: 'toggles-fixture',
    nodes: [
      HeadingNode,
      QuoteNode,
      ListNode,
      ListItemNode,
      DetailsNode,
      DetailsSummaryNode,
      ImageNode,
    ],
    theme,
    onError: (error) => {
      throw error;
    },
  });
  const [accessories, setAccessories] = createAccessoryStore();
  const [editable, setEditable] = createSignal(true);
  const [markdown, setMarkdown] = createSignal('');
  const transformers = EXTERNAL_TRANSFORMERS.filter(
    (transformer) =>
      !('dependencies' in transformer) ||
      editor.hasNodes(transformer.dependencies)
  );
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
        markdownShortcutsPlugin({
          transformers,
          triggerOnEnterTransformers: [],
        })(editor),
        togglePlugin({ accessories, setAccessories, isEditable: editable })(
          editor
        ),
        editor.registerUpdateListener(({ editorState }) => {
          editorState.read(
            () => setMarkdown($convertToMarkdownString(transformers)),
            { editor }
          );
        }),
        editor.registerEditableListener(setEditable)
      );
      editor.update(() => $convertFromMarkdownString(SOURCE, transformers), {
        discrete: true,
      });
    });

  return (
    <main class="bg-page text-ink min-h-dvh px-6 py-6">
      <div class="mx-auto max-w-3xl">
        <div class="mb-4 flex gap-2 text-sm print:hidden">
          <button
            type="button"
            class="rounded border border-edge px-2 py-1"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => editor.dispatchCommand(NODE_TRANSFORM, 'toggle')}
          >
            Turn into toggle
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
            class="w-full min-h-52 outline-none"
          />
          <DecoratorRenderer editor={editor} />
          <NodeAccessoryRenderer editor={editor} store={accessories} />
        </div>
        <pre
          data-testid="markdown"
          class="mt-6 whitespace-pre-wrap text-xs text-ink-muted print:hidden"
        >
          {markdown()}
        </pre>
      </div>
    </main>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
