import '@app/index.css';
import {
  DEFAULT_DARK_THEME,
  DEFAULT_LIGHT_THEME,
} from '@app/features/theme/constants';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { CollabProvider } from '@core/component/LexicalMarkdown/collaboration/CollabProvider';
import { FloatingMenuGroup } from '@core/component/LexicalMarkdown/context/FloatingMenuContext';
import {
  createLexicalWrapper,
  LexicalWrapperContext,
} from '@core/component/LexicalMarkdown/context/LexicalWrapperContext';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { selectionDataPlugin } from '@core/component/LexicalMarkdown/plugins/selection-data/selectionDataPlugin';
import {
  editorFocusSignal,
  editorStateAsMarkdown,
} from '@core/component/LexicalMarkdown/utils';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { onElementConnect } from '@core/util/onElementConnect';
import { createLoroManager } from '@macro-inc/collaboration/collab/manager';
import { createNoopLiveSyncSource } from '@macro-inc/collaboration/collab/source';
import { MARKDOWN_LORO_SCHEMA } from '@macro-inc/lexical-core/markdown-loro-schema';
import { markdownToLoroSnapshot } from '@macro-inc/lexical-core/markdown-loro-snapshot';
import { authKeys } from '@queries/auth/keys';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createEffect, createSignal, onCleanup, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { MarkdownPopup } from '../component/MarkdownPopup';
import { MarkdownDocumentProvider } from '../context/markdown-document-context';
import { createMarkdownDocumentState } from '../context/markdown-document-state';

const SAMPLE = [
  'The selection toolbar follows this paragraph.',
  'Pick a text color here.',
  'Try another highlight here.',
  'Center this paragraph.',
  '## Center this heading',
  '- A list item keeps its alignment.',
].join('\n\n');

initializeLexical();

function Fixture() {
  const params = new URLSearchParams(location.search);
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  applyTheme(
    params.get('theme') === 'dark' ? DEFAULT_DARK_THEME : DEFAULT_LIGHT_THEME
  );

  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  });
  client.setQueryData(authKeys.userInfo.queryKey, {
    id: 'toolbar-fixture',
    authenticated: true,
    permissions: [],
  });

  const documentId = 'selection-toolbar-fixture';
  const source = createNoopLiveSyncSource(documentId);
  const loroManager = createLoroManager(MARKDOWN_LORO_SCHEMA, { documentId });
  const [syncSource, setSyncSource] = createSignal<typeof source>();
  const [ready, setReady] = createSignal(false);
  const [editorFocus, setEditorFocus] = createSignal(false);
  const state = createMarkdownDocumentState();
  const isEditable = () => ready() && !state.editor.error();
  const wrapper = createLexicalWrapper({
    type: 'markdown-sync',
    namespace: documentId,
    withIds: true,
    isInteractable: isEditable,
  });
  const { editor, plugins, mapping } = wrapper;
  const [content, setContent] = createSignal<HTMLDivElement>();
  const [highlightLayer, setHighlightLayer] = createSignal<HTMLDivElement>();
  const [markdown, setMarkdown] = createSignal('');
  let column!: HTMLDivElement;

  plugins
    .richText()
    .list()
    .use(selectionDataPlugin(wrapper))
    .history(400, loroManager);
  state.editor.setMd({
    editor,
    mapping,
    plugins,
    selection: wrapper.selection,
  });
  plugins.onUpdate(({ editorState }) => {
    setMarkdown(editorStateAsMarkdown(editorState));
  });
  createEffect(() => editor.setEditable(isEditable()));
  onCleanup(editorFocusSignal(editor, setEditorFocus));

  const loadMarkdown = async () => {
    const snapshot = await markdownToLoroSnapshot(
      params.get('markdown') ?? SAMPLE
    );
    if (!snapshot) throw new Error('Could not import fixture markdown');
    await loroManager.ingest({ kind: 'dss', snapshot });
    setSyncSource(source);
  };
  fireAndForget(loadMarkdown(), documentId);

  onCleanup(() => {
    wrapper.cleanup();
    editor.setRootElement(null);
    client.clear();
  });

  return (
    <QueryClientProvider client={client}>
      <UserContextProvider>
        <MarkdownDocumentProvider
          context={{
            documentId: () => documentId,
            kind: () => 'document',
            documentSource: () => ({ type: 'sync', source }),
            permissions: {
              canComment: () => true,
              canEdit: () => true,
              isOwner: () => true,
            },
            persistedName: () => 'Selection toolbar',
            fallbackName: () => undefined,
            state,
            element: content,
          }}
        >
          <LexicalWrapperContext.Provider value={wrapper}>
            <FloatingMenuGroup>
              <div data-block-content ref={setContent} class="relative">
                <main
                  data-testid="document-scroll"
                  class="bg-page text-ink h-dvh overflow-y-auto"
                >
                  <div class="portal-scope relative min-h-[200dvh] px-6 pt-36">
                    <div
                      ref={column}
                      class="relative mx-auto w-full"
                      style={{
                        'max-width': params.has('narrow') ? '480px' : '768px',
                      }}
                    >
                      <div
                        ref={(root) =>
                          onElementConnect(root, () =>
                            editor.setRootElement(root)
                          )
                        }
                        data-testid="document-editor"
                        contentEditable={isEditable()}
                        role="textbox"
                        aria-label="Document content"
                        aria-multiline="true"
                        class="md w-full outline-none"
                      />
                      <div ref={setHighlightLayer} />
                      <Show when={syncSource()}>
                        <CollabProvider
                          editor={editor}
                          pluginManager={plugins}
                          editorContainerRef={column}
                          highlightLayerRef={highlightLayer()!}
                          mappings={mapping}
                          editorFocus={editorFocus}
                          setEditorReady={setReady}
                          setEditorError={state.editor.setError}
                          loroManager={loroManager}
                          syncSource={syncSource}
                          sourceReady={() => true}
                          canEdit={() => true}
                          editorError={state.editor.error}
                        />
                      </Show>
                      <MarkdownPopup
                        highlightLayerRef={highlightLayer()!}
                        lexicalMapping={mapping}
                      />
                    </div>
                  </div>
                </main>
              </div>
              {/* A control outside the document for outside-press checks. */}
              <button
                type="button"
                data-testid="outside-button"
                class="fixed right-6 top-6"
                onClick={(e) => {
                  const button = e.currentTarget;
                  button.dataset.clicks = String(
                    Number(button.dataset.clicks ?? 0) + 1
                  );
                }}
              >
                Outside
              </button>
              <output data-testid="document-markdown" hidden>
                {markdown()}
              </output>
            </FloatingMenuGroup>
          </LexicalWrapperContext.Provider>
        </MarkdownDocumentProvider>
      </UserContextProvider>
    </QueryClientProvider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
