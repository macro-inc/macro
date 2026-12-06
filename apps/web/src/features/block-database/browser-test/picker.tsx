import '@app/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { DecoratorRenderer } from '@core/component/LexicalMarkdown/component/core/DecoratorRenderer';
import { DatabaseCard } from '@core/component/LexicalMarkdown/component/decorator/DatabaseCard';
import { DocumentMention } from '@core/component/LexicalMarkdown/component/decorator/DocumentMention';
import { ActionMenu } from '@core/component/LexicalMarkdown/component/menu/ActionsMenu';
import { FloatingDatabasePicker } from '@core/component/LexicalMarkdown/component/menu/FloatingDatabasePicker';
import {
  createLexicalWrapper,
  LexicalWrapperContext,
} from '@core/component/LexicalMarkdown/context/LexicalWrapperContext';
import { actionsPlugin } from '@core/component/LexicalMarkdown/plugins/actions/actionsPlugin';
import { blockDecoratorNavigationPlugin } from '@core/component/LexicalMarkdown/plugins/block-decorator-navigation';
import { mentionsPlugin } from '@core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin';
import { selectionDataPlugin } from '@core/component/LexicalMarkdown/plugins/selection-data/selectionDataPlugin';
import { createMenuOperations } from '@core/component/LexicalMarkdown/shared/inlineMenu';
import { UserContextProvider } from '@core/context/user';
import {
  DocumentCardNode,
  DocumentMentionNode,
  setDecorator,
} from '@macro-inc/lexical-core';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { databasesKeys } from '@queries/storage/keys';
import type { ListedDatabase } from '@service-storage/generated/schemas/listedDatabase';
import { QueryClientProvider } from '@tanstack/solid-query';
import { $createParagraphNode, $createTextNode, $getRoot } from 'lexical';
import { createSignal, onCleanup, onMount } from 'solid-js';
import { render } from 'solid-js/web';
import { DEFAULT_DARK_THEME, DEFAULT_LIGHT_THEME } from '../../theme/constants';
import { applyTheme } from '../../theme/utils/themeUtils';
import { documentDatabaseDetail } from './document-data';

type PickerCall =
  | { kind: 'create'; name: string }
  | { kind: 'rename'; id: string; name: string }
  | { kind: 'trash' | 'restore'; id: string };

type FixtureTheme = 'light' | 'dark';

declare global {
  interface Window {
    databasePickerFixture: {
      list: ListedDatabase[];
      calls: PickerCall[];
      setTheme: (theme: FixtureTheme) => void;
    };
  }
}

const detail = documentDatabaseDetail();
const list: ListedDatabase[] = [
  { day: '10', name: 'Research notes' },
  { day: '14', name: 'Launch tasks' },
  { day: '11', name: 'Content calendar' },
  { day: '12', name: 'Design reviews' },
  { day: '09', name: 'Team directory' },
  { day: '13', name: 'Release checklist' },
].map(({ day, name }) => ({
  database: {
    ...detail.database,
    id: `${detail.database.id.slice(0, -2)}${day}`,
    name,
    created_at: `2026-10-${day}T00:00:00Z`,
  },
  grant: 'owner',
  tables: [],
}));
const setTheme = (theme: FixtureTheme) =>
  applyTheme(theme === 'light' ? DEFAULT_LIGHT_THEME : DEFAULT_DARK_THEME);
window.databasePickerFixture = { list, calls: [], setTheme };
setTheme('light');

setDecorator(DocumentCardNode, DatabaseCard);
setDecorator(DocumentMentionNode, DocumentMention);
queryClient.setDefaultOptions({
  queries: { retry: false, staleTime: Infinity },
});
queryClient.setQueryData(databasesKeys.list.queryKey, list);
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: detail.database.owner_id,
  authenticated: true,
  permissions: [],
});

function PickerFixture() {
  const wrapper = createLexicalWrapper({
    type: 'markdown',
    namespace: 'database-picker-fixture',
    isInteractable: () => true,
  });
  const editor = wrapper.editor;
  const menu = createMenuOperations();
  const [state, setState] = createSignal('');
  let root!: HTMLDivElement;

  wrapper.plugins
    .richText()
    .history()
    .use(selectionDataPlugin(wrapper))
    .use(mentionsPlugin({}))
    .use(actionsPlugin({ menu }))
    .use(blockDecoratorNavigationPlugin())
    .onUpdate(({ editorState }) => {
      setState(JSON.stringify(editorState.toJSON()));
    });
  onCleanup(wrapper.cleanup);
  onMount(() => {
    editor.setRootElement(root);
    editor.update(() => {
      const commandBlock = $createParagraphNode();
      $getRoot().append(
        $createParagraphNode().append($createTextNode('Launch plan')),
        commandBlock,
        $createParagraphNode().append($createTextNode('Next steps'))
      );
      commandBlock.selectStart();
    });
  });

  return (
    <LexicalWrapperContext.Provider value={wrapper}>
      <main class="min-h-screen bg-page p-8 text-ink">
        <div class="portal-scope relative mx-auto max-w-3xl">
          <div
            ref={root}
            contentEditable
            role="textbox"
            aria-label="Document"
            class="min-h-40 outline-none"
          />
          <DecoratorRenderer editor={editor} />
          <ActionMenu
            editor={editor}
            menu={menu}
            actionContext={{ disableMentionTracking: true }}
          />
          <FloatingDatabasePicker canEdit={() => true} />
        </div>
        <output aria-label="Document state" class="sr-only">
          {state()}
        </output>
      </main>
    </LexicalWrapperContext.Provider>
  );
}

render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <UserContextProvider>
            <PickerFixture />
          </UserContextProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  document.getElementById('root')!
);
