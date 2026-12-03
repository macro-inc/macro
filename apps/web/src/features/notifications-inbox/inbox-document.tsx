import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import {
  MarkdownDocument,
  MarkdownDocumentContent,
} from '@block-md/component/MarkdownDocument';
import { ModalsProvider } from '@block-md/component/ModalsProvider';
import { createMarkdownDocumentState } from '@block-md/context/markdown-document-state';
import {
  loadMarkdownDocument,
  type MarkdownDocumentData,
} from '@block-md/queries/markdown-document';
import { loadMarkdownCachedSnapshot } from '@block-md/queries/markdown-document-operations';
import type { MarkdownDocumentKind } from '@block-md/types';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import {
  StaticMarkdown,
  StaticMarkdownContext,
} from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { TaskPropertiesPreview } from '@core/component/TaskPropertiesPreview';
import { fireAndForget } from '@core/util/fireAndForget';
import { DocumentNotificationReadMarker } from '@notifications';
import {
  refreshDocumentMarkdown,
  useDocumentMarkdownQuery,
} from '@queries/storage/document-markdown';
import { invalidateDocumentLoadBundle } from '@queries/storage/documentLoad/documentLoadBundle';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button, cn } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import { FileDetailLoadGate } from '../drive-view/components/FileDetail';
import type { FeedDocumentProps } from './context/notifications-feed-host';

/** The height a document's picture shows before Show more, in pixels. */
const CLIPPED_HEIGHT_PX = 320;

/**
 * A Markdown document or task on a card of the Notifications feed: the
 * document itself, under the card's own title, and a task's status, people
 * and dates above it.
 *
 * Until its row is shown the card holds a picture of the document: its body as
 * Markdown, drawn read-only and clipped with Show more. Reading the body marks
 * nothing read, records no open, and joins no live viewers. Showing the row
 * (`live`) puts the document's editor in its place, in a frame as tall as the
 * picture was, so the card doesn't move; the editor loads, marks read and
 * tracks the document as the pane's preview does. Only the shown row's card is
 * live: the view's preview claim holds the document, which a tab mounts once.
 */
export function InboxDocument(props: FeedDocumentProps) {
  return (
    <InboxDocumentView
      {...props}
      editor={(documentId, kind) => (
        <LiveDocument documentId={documentId} kind={kind} />
      )}
    />
  );
}

/** `InboxDocument` with the editor its shown row puts in place of the picture. */
export function InboxDocumentView(
  props: FeedDocumentProps & {
    editor: (documentId: string, kind: MarkdownDocumentKind) => JSX.Element;
  }
) {
  const [expanded, setExpanded] = createSignal(false);
  const [frame, setFrame] = createSignal<HTMLElement>();
  const [content, setContent] = createSignal<HTMLElement>();
  const frameSize = createElementSize(frame);
  const contentSize = createElementSize(content);
  // The picture's height as the row was shown, held for the editor's frame:
  // while live the picture is gone, and the last height it had stays. A card
  // that mounts already live never had one, and takes the clipped height.
  const liveHeight = createMemo<number>((held) => {
    const measured = frameSize.height;
    if (props.live || !measured) return held;
    return Math.round(measured);
  }, CLIPPED_HEIGHT_PX);
  const overflows = () => (contentSize.height ?? 0) > CLIPPED_HEIGHT_PX;
  const kind = (): MarkdownDocumentKind =>
    props.document.subType?.type === 'task' ? 'task' : 'document';

  const body = useDocumentMarkdownQuery(() => props.document.id);
  // The row's news is the picture's cue to read the body again.
  createEffect(
    on(
      () => props.revision,
      () => refreshDocumentMarkdown(props.document.id),
      { defer: true }
    )
  );

  return (
    <div class="flex min-w-0 flex-col gap-3">
      <Show when={kind() === 'task'}>
        <TaskPropertiesPreview taskId={props.document.id} mode="all" />
      </Show>
      <Show
        when={props.live}
        fallback={
          <Switch>
            <Match when={body.isPending}>
              <ListSkeleton.Root
                label={t('notificationsInbox.feedDocumentLoading')}
                class="flex flex-col gap-2 py-1"
              >
                <ListSkeleton.Bar class="w-11/12" />
                <ListSkeleton.Bar class="w-4/5" />
                <ListSkeleton.Bar class="w-2/3" />
              </ListSkeleton.Root>
            </Match>
            {/* A read that fails after the body arrived keeps the body. */}
            <Match when={body.data !== undefined}>
              <div
                ref={setFrame}
                data-feed-document-picture=""
                class={cn(
                  'relative min-w-0',
                  !expanded() && 'max-h-80 overflow-hidden'
                )}
              >
                <div ref={setContent} class="text-sm wrap-break-word">
                  {/* The picture reads its Markdown once: a new body draws anew. */}
                  <Show when={body.data} keyed>
                    {(markdown) => (
                      <StaticMarkdownContext>
                        <StaticMarkdown
                          inert
                          target="internal"
                          markdown={markdown}
                        />
                      </StaticMarkdownContext>
                    )}
                  </Show>
                </div>
                <Show when={!expanded() && overflows()}>
                  <div class="pointer-events-none absolute inset-x-0 bottom-0 h-12 bg-linear-to-t from-(--inbox-row-surface) to-transparent" />
                </Show>
              </div>
              <Show when={overflows()}>
                <Button
                  variant="ghost"
                  size="sm"
                  class="self-start"
                  aria-expanded={expanded()}
                  onClick={() => setExpanded((open) => !open)}
                >
                  {expanded()
                    ? t('notificationsInbox.feedShowLess')
                    : t('notificationsInbox.feedShowMore')}
                </Button>
              </Show>
            </Match>
            <Match when={body.isError}>
              <div class="flex items-center gap-2 text-sm text-ink-muted">
                <span>{t('notificationsInbox.feedDocumentFailed')}</span>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() =>
                    fireAndForget(body.refetch(), 'notifications-inbox')
                  }
                >
                  {t('notificationsInbox.feedRetry')}
                </Button>
              </div>
            </Match>
          </Switch>
        }
      >
        <div
          data-feed-document-editor=""
          class="relative flex min-h-0 min-w-0 flex-col overflow-hidden"
          style={{ height: `${liveHeight()}px` }}
        >
          {props.editor(props.document.id, kind())}
        </div>
      </Show>
    </div>
  );
}

/** The document's editor, as the pane's preview loads it, without its header. */
function LiveDocument(props: {
  documentId: string;
  kind: MarkdownDocumentKind;
}) {
  return (
    <FileDetailLoadGate
      recover={invalidateDocumentLoadBundle}
      documentId={props.documentId}
      entityType="md"
      label={props.kind === 'task' ? 'task' : 'document'}
      load={loadMarkdownDocument}
      dispose={(data) => data.source.cleanup()}
    >
      {(data) => (
        <LiveDocumentContent
          documentId={props.documentId}
          kind={props.kind}
          data={data}
        />
      )}
    </FileDetailLoadGate>
  );
}

function LiveDocumentContent(props: {
  documentId: string;
  kind: MarkdownDocumentKind;
  data: MarkdownDocumentData;
}) {
  const panel = useSplitPanelOrThrow();
  const notificationSource = useGlobalNotificationSource();
  const state = createMarkdownDocumentState();
  return (
    <MarkdownDocument
      documentId={props.documentId}
      kind={props.kind}
      state={state}
      documentSource={{ type: 'sync', source: props.data.source }}
      permissions={props.data.permissions}
      persistedName={props.data.metadata.documentName ?? ''}
      fallbackName={undefined}
    >
      <ModalsProvider>
        <DocumentNotificationReadMarker
          notificationSource={notificationSource}
          documentId={props.documentId}
        />
        <MarkdownDocumentContent
          hotkeyScope={panel.splitHotkeyScope}
          doInitialSync={props.data.doInitialSync}
          loadCachedSnapshot={() =>
            loadMarkdownCachedSnapshot(props.documentId)
          }
        />
      </ModalsProvider>
    </MarkdownDocument>
  );
}
