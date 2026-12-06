import { DatabaseCardSkeleton } from '@app/features/block-database/component/DatabaseCardSkeleton';
import { lazy } from '@core/util/lazy';
import {
  $convertCardToMention,
  $isDocumentCardNode,
  type DocumentCardDecoratorProps,
} from '@macro-inc/lexical-core';
import { Card } from '@ui';
import { $getNodeByKey, $isElementNode, SKIP_DOM_SELECTION_TAG } from 'lexical';
import { createSignal, onCleanup, Show, Suspense, useContext } from 'solid-js';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import { takeDatabaseMountFocus } from '../../plugins/actions/database-title-focus';
import { LexicalInteractiveBoundary } from '../core/LexicalInteractiveBoundary';

const DocumentDatabase = lazy(async () => ({
  default: (await import('@app/features/block-database/document-database'))
    .DocumentDatabase,
}));

/** Database cards use their own metadata and editor, never document previews. */
export function DatabaseCard(props: DocumentCardDecoratorProps) {
  const wrapper = useContext(LexicalWrapperContext);
  const [collapsed, setCollapsed] = createSignal(false);
  const [params, setParams] = createSignal(props.blockParams ?? {});
  // Set by the database picker for a database it just created.
  const mountFocus = wrapper
    ? takeDatabaseMountFocus(wrapper.editor, props.key)
    : undefined;
  const leave = () => {
    if (!wrapper) return;
    const editor = wrapper.editor;
    editor.focus();
    editor.update(() => {
      const node = $getNodeByKey(props.key);
      if (!$isDocumentCardNode(node)) return;
      const next = node.getNextSibling();
      if ($isElementNode(next)) next.selectStart();
      else node.selectNext();
    });
  };
  let savedParams = props.blockParams;
  if (wrapper)
    onCleanup(
      wrapper.editor.registerUpdateListener(({ editorState }) => {
        editorState.read(() => {
          const node = $getNodeByKey(props.key);
          if (!$isDocumentCardNode(node)) return;
          const next = node.getBlockParams();
          if (next !== savedParams) {
            savedParams = next;
            setParams(next);
          }
        });
      })
    );
  const changeLocation = (params: Record<string, string>) => {
    setParams(params);
    if (!wrapper?.editor.isEditable() || !wrapper.isInteractable()) return;
    wrapper.editor.update(
      () => {
        const node = $getNodeByKey(props.key);
        if ($isDocumentCardNode(node)) node.setBlockParams(params);
      },
      { tag: SKIP_DOM_SELECTION_TAG }
    );
  };
  const toggle = () => {
    if (!wrapper?.editor.isEditable() || !wrapper.isInteractable()) {
      setCollapsed(!collapsed());
      return;
    }
    wrapper.editor.update(() => {
      const node = $getNodeByKey(props.key);
      if ($isDocumentCardNode(node)) $convertCardToMention(node).selectEnd();
    });
  };
  const placeholder = () => (
    <Card variant="raised" class="my-2 px-3 py-2 text-sm text-ink-muted">
      {props.documentName || 'Database'}
    </Card>
  );
  return (
    <Show when={!wrapper?.skipPreviewFetch} fallback={placeholder()}>
      <Suspense
        fallback={
          <DatabaseCardSkeleton
            name={props.documentName || 'Database'}
            collapsed={collapsed()}
          />
        }
      >
        <LexicalInteractiveBoundary>
          <DocumentDatabase
            databaseId={props.documentId}
            name={props.documentName}
            params={params()}
            collapsed={collapsed()}
            onToggle={toggle}
            onLocationChange={changeLocation}
            mountFocus={mountFocus}
            onLeave={leave}
          />
        </LexicalInteractiveBoundary>
      </Suspense>
    </Show>
  );
}
