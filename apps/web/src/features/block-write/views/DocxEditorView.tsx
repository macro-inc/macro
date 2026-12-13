import { PageJumpButton } from '@app/components/discussion/page-jump-button';
import { t } from '@app/lib/i18n';
import { createOfficeImageDrop } from '@core/component/OfficeImageDrop/create-office-image-drop';
import { OfficeImageDropOverlay } from '@core/component/OfficeImageDrop/OfficeImageDropOverlay';
import {
  blobToBase64,
  normalizeImageForEngine,
} from '@core/component/OfficeImageDrop/office-image-drop-core';
import type { EditOp, PageRect, Pos } from '@core/docx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import type { MessageListItem } from '@service-storage/messages';
import { Skeleton } from '@ui';
import type { LoroDoc } from 'loro-crdt';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { match } from 'ts-pattern';
import { DocxFindBar } from '../components/DocxFindBar';
import { DocxPhoneBar } from '../components/DocxPhoneBar';
import {
  type DocxAlignment,
  type DocxParagraphStyle,
  DocxRibbon,
  type DocxRibbonProps,
  type DocxTableOp,
} from '../components/DocxRibbon';
import {
  createDocxComments,
  type DocxComments,
} from '../primitives/create-docx-comments';
import {
  createDocxEditor,
  type DocxEditor,
  PX_PER_PT,
} from '../primitives/create-docx-editor';
import { createDocxFind } from '../primitives/create-docx-find';
import type { DocxPeer, DocxSelection } from '../queries/docx-session';
import type { WordSearchHit } from '../word-route';
import { DocxCollaboratorCarets } from './DocxCollaborators';
import {
  DocxPages,
  type PageGeometry,
  pageGeometry,
  pagePointAt,
  toColumn,
} from './DocxPages';

/** Room for a comment card (280px) and its inset beside the page. */
const MARGIN_WIDTH = 296;
/** Horizontal padding around the pages. */
const SIDE_PADDING = 32;
/** The narrowest the page gets beside comment cards; narrower panes scroll. */
const PAGE_MIN_WIDTH = 480;

export type DocxMarginContext = {
  comments: DocxComments;
  geometry: Accessor<PageGeometry>;
  /** Top of the selected text, when there is a selection to comment on. */
  selectionTop: Accessor<number | null>;
};

export type DocxEditorViewProps = {
  /**
   * Where the commands go: the ribbon above the pages, or a phone's bar
   * below them. The block's entry decides by device.
   */
  commands: 'ribbon' | 'phone';
  /** Collaborative document, or null for a read-only original. */
  doc: LoroDoc | null;
  original?: Uint8Array;
  canEdit: boolean;
  canComment: Accessor<boolean>;
  fileName: string;
  peers: Accessor<DocxPeer[]>;
  displayName: (userId: string | undefined) => string;
  /** The name this person's tracked changes are recorded under. */
  author?: string;
  /** The document's id (for pasting copied content back losslessly). */
  documentId?: string;
  onSelection?: (selection: DocxSelection | undefined) => void;
  /** Comment roots for this document; omit to disable commenting. */
  commentRoots?: Accessor<MessageListItem[]>;
  /** Margin content (comment threads) laid out beside the page. */
  margin?: (context: DocxMarginContext) => JSX.Element;
  /** Content below the page (discussion, detached comments). */
  footer?: (comments: DocxComments) => JSX.Element;
  actions?: (download: () => void) => JSX.Element;
  onDownload: () => void;
  onError?: (error: unknown) => void;
  /** A search hit to open at; each new value moves to it. */
  searchHit?: Accessor<WordSearchHit | undefined>;
  /** The mounted editor, for actions outside its toolbar (file menu Download). */
  onReady?: (editor: DocxEditor) => void;
};

/** The collaborative DOCX editor: toolbar, pages, collaborators and comments. */
export function DocxEditorView(props: DocxEditorViewProps) {
  const download = () => props.onDownload();
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const [pageColumn, setPageColumn] = createSignal<HTMLDivElement>();
  let editorRoot: HTMLDivElement | undefined;
  let input: HTMLTextAreaElement | undefined;
  let selectionTimer: ReturnType<typeof setTimeout> | undefined;

  const editor = createDocxEditor({
    doc: props.doc,
    documentId: props.documentId,
    original: props.original,
    editable: props.canEdit,
    author: props.author,
    onError: props.onError,
    onSelection: (selection) => {
      // Presence updates are throttled; the caret moves with every key.
      clearTimeout(selectionTimer);
      selectionTimer = setTimeout(
        () =>
          props.onSelection?.(
            selection
              ? {
                  block: selection.focus.block,
                  offset: selection.focus.offset,
                }
              : undefined
          ),
        80
      );
    },
  });
  onCleanup(() => clearTimeout(selectionTimer));

  createEffect(() => {
    if (editor.ready()) props.onReady?.(editor);
  });

  const geometry = pageGeometry(editor);

  const comments = createDocxComments({
    doc: props.doc,
    roots: () => props.commentRoots?.() ?? [],
    geometry: {
      revision: editor.revision,
      paragraphs: editor.paragraphs,
      documentComments: editor.documentComments,
      rangeRects: editor.rangeRects,
      selection: () => editor.state()?.range,
    },
    canEdit: () => props.canEdit,
  });

  /** Scrolls a page rectangle into view (a third of the way down). */
  function reveal(rect: PageRect | undefined) {
    const element = scroller();
    const column = element?.querySelector<HTMLElement>('[data-docx-pages]');
    const box = rect && toColumn(geometry(), rect);
    if (!element || !column || !box) return;
    const top =
      column.getBoundingClientRect().top -
      element.getBoundingClientRect().top +
      element.scrollTop +
      box.top;
    const margin = 96;
    if (
      top < element.scrollTop + margin ||
      top + box.height > element.scrollTop + element.clientHeight - margin
    )
      element.scrollTop = Math.max(0, top - element.clientHeight / 3);
  }

  const find = createDocxFind({
    search: (query, options) => editor.find(query, options),
    selectedText: () => editor.selectedText(),
    revision: editor.revision,
    run: (ops) => editor.run(ops),
    reveal: (match) => reveal(match.rects[0]),
  });

  async function openAtHit(hit: WordSearchHit) {
    const at = { block: hit.blockId, offset: 0 };
    editor.run([{ op: 'select', anchor: at, focus: at }]);
    if (!hit.query) return;
    // The find starts from the selection, so it runs once the move landed,
    // unless a newer hit came in meanwhile.
    await editor.idle();
    if (props.searchHit?.()?.seek !== hit.seek) return;
    find.seek(hit.query);
  }

  // A search hit opens the document at its paragraph: the caret goes to the
  // paragraph and the find bar makes the hit's match current from there on.
  createEffect(
    on(
      () => [props.searchHit?.(), editor.ready()] as const,
      ([hit, ready]) => {
        if (!ready || !hit) return;
        fireAndForget(openAtHit(hit), 'docx-search-hit');
      }
    )
  );

  const closeFind = () => {
    find.close();
    input?.focus();
  };

  // The right gutter holds the comment margin: with cards or a draft showing
  // it keeps their width, otherwise only room for the comment button.
  const showsCards = () =>
    !!props.margin && (comments.located().length > 0 || !!comments.draft());
  const gutter = () => (showsCards() ? MARGIN_WIDTH : 48);

  // Fit the pages to the width available, never above 100%. Beside comment
  // cards the page keeps a legible width and the pane scrolls sideways.
  createEffect(() => {
    const element = scroller();
    if (!element) return;
    const floor = showsCards() ? PAGE_MIN_WIDTH : 0;
    const right = gutter();
    const fit = () => {
      const pages = editor.pages();
      if (!pages.length) return;
      const widest = Math.max(...pages.map((p) => p.width)) * PX_PER_PT;
      const available = Math.max(
        floor,
        element.clientWidth - SIDE_PADDING * 2 - right
      );
      editor.setZoom(Math.min(1, Math.max(0.3, available / widest)));
    };
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    fit();
    onCleanup(() => observer.disconnect());
  });

  // Comments anchor in the body, not in headers, footers or notes.
  const selectionTop = createMemo<number | null>(() => {
    const state = editor.state();
    const first = state?.rects[0];
    if (!first || state.story.kind !== 'body') return null;
    return toColumn(geometry(), first)?.top ?? null;
  });

  const paragraphStyles = createMemo<DocxParagraphStyle[]>(() => {
    const all = editor.styles();
    const quick = all.filter((s) => s.quick);
    const current = editor.state()?.format.style;
    const shown = quick.length ? quick : all.slice(0, 12);
    const list = shown.map((s) => ({ id: s.id, name: s.name }));
    const extra = current && all.find((s) => s.id === current);
    if (extra && !list.some((s) => s.id === extra.id))
      list.push({ id: extra.id, name: extra.name });
    return list;
  });

  const beginComment = () => {
    if (!comments.beginDraft())
      props.onError?.(new Error('Select text to comment on.'));
  };

  const onTextClick = (pos: Pos) => {
    if (!props.commentRoots) return;
    const hit = comments.threadAt(pos);
    if (hit) comments.setActive(hit);
    else if (!comments.draft()) comments.setActive(null);
  };

  const format = () => editor.state()?.format;

  /** Runs a toolbar command and returns focus to the document. */
  const command = (ops: EditOp[]) => {
    editor.run(ops);
    input?.focus();
  };

  const tableOp = (op: DocxTableOp): EditOp =>
    match(op)
      .with('rowAbove', (): EditOp => ({ op: 'insertRow', below: false }))
      .with('rowBelow', (): EditOp => ({ op: 'insertRow', below: true }))
      .with('columnLeft', (): EditOp => ({ op: 'insertColumn', right: false }))
      .with('columnRight', (): EditOp => ({ op: 'insertColumn', right: true }))
      .with('deleteRow', (): EditOp => ({ op: 'deleteRow' }))
      .with('deleteColumn', (): EditOp => ({ op: 'deleteColumn' }))
      .with('deleteTable', (): EditOp => ({ op: 'deleteTable' }))
      .exhaustive();

  /** At most this many matches are highlighted (the count shows them all). */
  const HIGHLIGHTED = 5000;

  const findHighlights = (g: Accessor<PageGeometry>) => (
    <Show when={find.open()}>
      <For each={find.matches().slice(0, HIGHLIGHTED)}>
        {(match, index) => (
          <For each={match.rects}>
            {(rect) => {
              const box = () => toColumn(g(), rect);
              return (
                <Show when={box()}>
                  {(b) => (
                    <div
                      class="absolute"
                      classList={{
                        'docx-find': index() !== find.current(),
                        'docx-find-current': index() === find.current(),
                      }}
                      data-docx-find-match={index()}
                      style={{
                        left: `${b().left}px`,
                        top: `${b().top}px`,
                        width: `${b().width}px`,
                        height: `${b().height}px`,
                      }}
                    />
                  )}
                </Show>
              );
            }}
          </For>
        )}
      </For>
    </Show>
  );

  const commentHighlights = (g: Accessor<PageGeometry>) => (
    <Show when={props.commentRoots}>
      <For each={comments.located()}>
        {(thread) => (
          <For each={thread.rects}>
            {(rect) => {
              const box = () => toColumn(g(), rect);
              return (
                <Show when={box()}>
                  {(b) => (
                    <div
                      class="absolute"
                      classList={{
                        'docx-comment': comments.active() !== thread.id,
                        'docx-comment-active': comments.active() === thread.id,
                        hidden:
                          thread.resolved && comments.active() !== thread.id,
                      }}
                      data-docx-comment-highlight={thread.id}
                      style={{
                        left: `${b().left}px`,
                        top: `${b().top}px`,
                        width: `${b().width}px`,
                        height: `${b().height}px`,
                      }}
                    />
                  )}
                </Show>
              );
            }}
          </For>
        )}
      </For>
    </Show>
  );

  /** What the ribbon and the phone's command bar show and do (getters, so
   * they stay reactive when spread). */
  const ribbonProps: DocxRibbonProps = {
    get canEdit() {
      return props.canEdit;
    },
    get canComment() {
      return (
        !!props.commentRoots &&
        props.canComment() &&
        editor.state()?.story.kind === 'body'
      );
    },
    get format() {
      return {
        bold: format()?.bold,
        italic: format()?.italic,
        underline: format()?.underline,
        strike: format()?.strike,
        superscript: format()?.superscript,
        subscript: format()?.subscript,
      };
    },
    get fontSize() {
      return format()?.size ?? null;
    },
    get fontFamily() {
      return format()?.font ?? null;
    },
    get color() {
      return format()?.color ?? null;
    },
    get highlight() {
      return format()?.highlight ?? null;
    },
    get lineSpacing() {
      return format()?.lineSpacing ?? null;
    },
    get inTable() {
      return !!format()?.table;
    },
    get paragraphStyle() {
      return format()?.style ?? null;
    },
    get paragraphStyles() {
      return paragraphStyles();
    },
    get showMarkup() {
      return editor.markup();
    },
    get tracking() {
      return !!format()?.tracking;
    },
    get onRevision() {
      return !!format()?.revision;
    },
    onFormat: (key) => command([{ op: 'toggleFormat', format: key }]),
    onFontSize: (size) => command([{ op: 'setFormat', size }]),
    onFontFamily: (font) => command([{ op: 'setFormat', font }]),
    onColor: (color) => command([{ op: 'setFormat', color }]),
    onHighlight: (highlight) => command([{ op: 'setFormat', highlight }]),
    onClearFormat: () => command([{ op: 'clearFormat' }]),
    onIndent: (forward) => command([{ op: 'indent', forward }]),
    onLineSpacing: (value) =>
      command([{ op: 'setParagraph', lineSpacing: { rule: 'auto', value } }]),
    onTable: (op) => command([tableOp(op)]),
    onRefocus: () => input?.focus(),
    onParagraphStyle: (id) => {
      if (id) editor.run([{ op: 'setStyle', style: id }]);
      input?.focus();
    },
    onList: (kind) => command([{ op: 'toggleList', kind }]),
    onAlign: (alignment: DocxAlignment) =>
      command([{ op: 'setParagraph', align: alignment }]),
    onUndo: () => {
      fireAndForget(editor.undo(), 'docx-editor');
      input?.focus();
    },
    onRedo: () => {
      fireAndForget(editor.redo(), 'docx-editor');
      input?.focus();
    },
    onInsertTable: () => command([{ op: 'insertTable', rows: 3, cols: 3 }]),
    onInsertNote: (endnote) => command([{ op: 'insertNote', endnote }]),
    get inBody() {
      return editor.state()?.story.kind === 'body';
    },
    onToggleMarkup: () => {
      fireAndForget(editor.setMarkup(!editor.markup()), 'docx-editor');
      input?.focus();
    },
    onToggleTracking: () =>
      command([{ op: 'setTracking', on: !format()?.tracking }]),
    onAccept: (all) => command([{ op: 'acceptChanges', all }]),
    onReject: (all) => command([{ op: 'rejectChanges', all }]),
    onComment: beginComment,
    onFind: () => find.show(false),
  };

  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  const insertImages = async (
    files: File[],
    point?: { clientX: number; clientY: number }
  ) => {
    if (disposed || !props.canEdit || !editor.ready()) return;
    const ops: EditOp[] = [];
    if (point) {
      const column =
        scroller()?.querySelector<HTMLElement>('[data-docx-pages]');
      if (column) {
        const bounds = column.getBoundingClientRect();
        if (
          point.clientX >= bounds.left &&
          point.clientX <= bounds.right &&
          point.clientY >= bounds.top &&
          point.clientY <= bounds.bottom
        ) {
          const pagePoint = pagePointAt(
            bounds,
            geometry(),
            point.clientX,
            point.clientY
          );
          if (pagePoint) {
            const pos = await editor
              .hitTest(pagePoint.page, pagePoint.x, pagePoint.y)
              .catch(() => null);
            if (disposed || !props.canEdit || !editor.ready()) return;
            if (pos) ops.push({ op: 'select', anchor: pos, focus: pos });
          }
        }
      }
    }

    let failed = 0;
    for (const file of files) {
      if (disposed || !props.canEdit || !editor.ready()) return;
      try {
        const normalized = await normalizeImageForEngine(
          file,
          file.name || 'Picture',
          ['png', 'jpeg', 'gif']
        );
        const data = await blobToBase64(normalized);
        ops.push({
          op: 'insertImage',
          data,
          description: file.name || 'Picture',
        });
      } catch {
        failed++;
      }
    }

    if (disposed || !props.canEdit || !editor.ready()) return;

    if (ops.some((op) => op.op === 'insertImage')) {
      editor.run(ops);
      input?.focus();
    } else if (failed > 0) {
      props.onError?.(new Error('That picture could not be inserted.'));
    }
  };

  const imageDrop = createOfficeImageDrop({
    canEdit: () => props.canEdit,
    enabled: () => editor.ready(),
    ignoreTarget: (target) => {
      const el =
        target instanceof Element
          ? target
          : target instanceof Node
            ? target.parentElement
            : null;
      return Boolean(el?.closest('[data-docx-margin], [data-docx-footer]'));
    },
    onInsertImages: insertImages,
    onError: (message) => props.onError?.(new Error(message)),
  });

  return (
    <div
      ref={(el) => {
        editorRoot = el;
        imageDrop.guardRef(el);
      }}
      class="flex size-full min-h-0 min-w-0 flex-col bg-panel"
    >
      {/* A DOCX is authored for paper: the engine draws white sheets with the
          document's own colours whatever the app theme is. */}
      <style>{`.docx-sheet { background: #fff; }
.docx-selection { background-color: oklch(from var(--color-accent, #3b82f6) l c h / 0.28); }
.docx-caret { background-color: #000; animation: docx-blink 1.06s steps(1) infinite; }
@keyframes docx-blink { 50% { opacity: 0; } }
.docx-composition { background: #fff; color: #000; text-decoration: underline; }
.docx-comment { background-color: oklch(from var(--color-yellow) l c h / 0.28); border-bottom: 2px solid oklch(from var(--color-yellow) l c h / 0.7); }
.docx-comment-active { background-color: oklch(from var(--color-yellow) l c h / 0.55); border-bottom: 2px solid oklch(from var(--color-yellow) l c h / 0.9); }
.docx-find { background-color: oklch(from var(--color-orange) l c h / 0.3); }
.docx-find-current { background-color: oklch(from var(--color-orange) l c h / 0.6); box-shadow: 0 0 0 1px oklch(from var(--color-orange) l c h / 0.9); }
.docx-veil { background: rgb(255 255 255 / 0.55); }
.docx-story-edge { border-color: oklch(from var(--color-accent, #3b82f6) l c h / 0.8); }`}</style>
      {props.actions?.(download)}
      <Show when={props.commands === 'ribbon'}>
        <DocxRibbon {...ribbonProps} />
      </Show>
      <div
        ref={imageDrop.ref}
        data-docx-drop-surface=""
        class="relative flex min-h-0 flex-1 flex-col"
      >
        <div
          ref={setScroller}
          class="relative min-h-0 flex-1 overflow-auto bg-panel"
          data-docx-scroller
        >
          <div
            class="relative grid gap-x-2 pt-6 pb-24"
            style={{
              'grid-template-columns': `minmax(${SIDE_PADDING}px, 1fr) ${geometry().width}px minmax(${gutter()}px, 1fr)`,
            }}
          >
            <div ref={setPageColumn} class="relative col-start-2 min-w-0">
              <DocxPages
                editor={editor}
                scroller={scroller()}
                editable={props.canEdit}
                documentId={props.documentId}
                editorRoot={() => editorRoot}
                onInsertImages={(files) =>
                  fireAndForget(insertImages(files), 'docx-paste-image')
                }
                onTextClick={onTextClick}
                onComment={props.commentRoots ? beginComment : undefined}
                onFind={(replace) => find.show(replace && props.canEdit)}
                onFindNext={(forward) => {
                  if (!find.open()) return;
                  if (forward) find.next();
                  else find.previous();
                }}
                inputRef={(el) => {
                  input = el;
                }}
                overlay={(g) => (
                  <>
                    {findHighlights(g)}
                    {commentHighlights(g)}
                    <DocxCollaboratorCarets
                      peers={props.peers()}
                      geometry={g}
                      revision={editor.revision}
                      caretAt={editor.caretAt}
                      displayName={props.displayName}
                    />
                  </>
                )}
              />
              <Show when={!editor.ready()}>
                <Skeleton.Root
                  label={t('documentLoading.document')}
                  class="pointer-events-none absolute inset-x-0 top-24 mx-auto flex w-full max-w-2xl flex-col gap-4 px-12"
                >
                  <Skeleton.Line size="lg" width="1/2" />
                  <Skeleton.Text lines={5} size="sm" />
                  <Skeleton.Text lines={4} size="sm" />
                </Skeleton.Root>
              </Show>
            </div>
            <Show when={props.margin}>
              {(renderMargin) => (
                <div class="relative col-start-3 min-w-0" data-docx-margin>
                  {renderMargin()({ comments, geometry, selectionTop })}
                </div>
              )}
            </Show>
          </div>
          <Show when={props.footer}>
            {(renderFooter) => (
              <div
                class="mx-auto flex max-w-3xl flex-col gap-6 px-4 pb-16"
                data-docx-footer=""
              >
                {renderFooter()(comments)}
              </div>
            )}
          </Show>
        </div>
        {/* The footer holds the discussion: only then is there an end to jump
            to. */}
        <Show when={props.footer}>
          <PageJumpButton scroller={scroller} column={pageColumn} />
        </Show>
        <Show when={find.open()}>
          <div class="absolute top-2 right-4 z-10">
            <DocxFindBar
              query={find.query()}
              replacement={find.replacement()}
              matchCase={find.matchCase()}
              wholeWord={find.wholeWord()}
              count={find.matches().length}
              current={find.current()}
              truncated={find.truncated()}
              replaced={find.replaced()}
              replacing={find.replacing()}
              canEdit={props.canEdit}
              focusRequest={find.focusRequest()}
              onQuery={find.setQuery}
              onReplacement={find.setReplacement}
              onToggleMatchCase={find.toggleMatchCase}
              onToggleWholeWord={find.toggleWholeWord}
              onToggleReplace={() => find.setReplacing((v) => !v)}
              onNext={find.next}
              onPrevious={find.previous}
              onReplace={() => find.replace(props.canEdit)}
              onReplaceAll={() => find.replaceAll(props.canEdit)}
              onClose={closeFind}
            />
          </div>
        </Show>
        <OfficeImageDropOverlay active={imageDrop.isDraggingOver()} />
      </div>
      <Show when={props.commands === 'phone'}>
        <DocxPhoneBar {...ribbonProps} />
      </Show>
    </div>
  );
}
