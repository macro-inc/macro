import { usePending } from '@app/observability/flow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { resolvePastedMacroAppUrl } from '@core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin';
import { toast } from '@core/component/Toast/Toast';
import {
  fileTypeToBlockName,
  resolveBlockAlias,
} from '@core/constant/allBlocks';
import { SERVER_HOSTS, staticFileIdEndpoint } from '@core/constant/servers';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import type { GraphicsEditor, TextMeasurer } from '@macro-inc/graphics';
import {
  createGraphicsEditor,
  createGraphicsEditorFromBackend,
  screenToWorld,
} from '@macro-inc/graphics';
import {
  type ArtifactLibraryEdit,
  createLoroGraphicsBackendFromDoc,
  type GraphicsPresence,
} from '@macro-inc/graphics/loro';
import { fetchDocumentMetadata } from '@queries/storage/document-metadata';
import { until } from '@solid-primitives/promise';
import type { LoroDoc } from 'loro-crdt';
import { createSignal, Match, onCleanup, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { CanvasBlockEmbed } from './block-embed-adapter';
import { createCanvasClipboard } from './clipboard';
import type { CanvasMode } from './components/canvas-mode-tabs';
import {
  type ArtifactImageStore,
  ArtifactLibraryContext,
  NO_ARTIFACT_LIBRARY,
  useArtifactLibrary,
} from './context/artifact-library';
import { readSharedCanvas } from './core/collaboration';
import type { CanvasFile } from './core/document-format';
import { isSlideSource } from './core/slide-document';
import { registerCanvasNextHotkeys } from './hotkeys';
import { createArtifactComponents } from './primitives/create-artifact-components';
import {
  type ArtifactImportFailure,
  createArtifactImport,
} from './primitives/create-artifact-import';
import { createAssetState } from './primitives/create-asset-state';
import { createCanvasPresence } from './primitives/create-canvas-presence';
import { createCanvasState } from './primitives/create-canvas-state';
import { createCanvasInsertState } from './primitives/create-insert-state';
import { observeObjectSnapping } from './primitives/observe-object-snapping';
import { importTextClipboard } from './primitives/text-lexical';
import { canvasAssetSource, uploadCanvasImage } from './queries/assets';
import type { CanvasSession } from './queries/canvas-session';
import { CanvasReadOnlyView } from './views/canvas-read-only-view';
import { CanvasView } from './views/canvas-view';
import { MobileCanvasEmbeddedView } from './views/mobile/canvas-embedded-view';
import { MobileCanvasReadOnlyView } from './views/mobile/canvas-read-only-view';
import { MobileCanvasView } from './views/mobile/canvas-view';
import { ReadOnlyDeckView } from './views/read-only-deck-view';
import type { CanvasViewProps } from './views/shared/canvas-view-parts';
import { SlidesView } from './views/slides-view';
import { createCanvasTextMeasurer } from './views/text-content';

/** Uploaded images an artifact shows, kept by the static file service. */
const ARTIFACT_IMAGES: ArtifactImageStore = {
  url: staticFileIdEndpoint,
  sources: [`${SERVER_HOSTS['static-file']}/file/`],
  upload: uploadCanvasImage,
};

/** What a failed import tells the person. */
const importFailureMessage = (failure: ArtifactImportFailure) =>
  match(failure)
    .with(
      { kind: 'no-index' },
      () =>
        'Pick the project folder, or its zip, with deck.json or canvas.json in it'
    )
    .with({ kind: 'invalid-index' }, ({ path }) => `${path} could not be read`)
    .with({ kind: 'empty' }, () => 'That project has no slides or artboards')
    .with({ kind: 'too-large' }, ({ name }) => `${name} is too large to import`)
    .with({ kind: 'read-only' }, () => 'This canvas cannot be changed')
    .with({ kind: 'unreadable' }, () => 'That file could not be opened')
    .with(
      { kind: 'deck-not-offered' },
      () => 'That project is a slide deck, which cannot be imported yet'
    )
    .exhaustive();

/** A canvas holding slides opens as a deck; any other as the board. */
const initialMode = (editor: GraphicsEditor): CanvasMode =>
  Object.values(editor.document.items).some(
    (item) => item.type === 'artifact' && isSlideSource(item.geometry.html)
  )
    ? 'slides'
    : 'canvas';

/**
 * Where a canvas opens: on its slides only when decks are offered; undefined
 * for one that would, while that is not known yet.
 */
const openingMode = (
  opensOnSlides: boolean,
  decks: boolean | undefined
): CanvasMode | undefined => {
  if (!opensOnSlides) return 'canvas';
  if (decks === undefined) return undefined;
  return decks ? 'slides' : 'canvas';
};

export function CanvasNextEditor(props: {
  documentId: string;
  initial: CanvasFile;
  doc?: LoroDoc;
  session?: CanvasSession;
  displayName?: (userId: string | undefined) => string;
  canEdit: boolean;
  isEmbedded?: boolean;
  /** Opened as a deck: it opens on its slides, and a new one on its first. */
  deck?: boolean;
  /**
   * Whether decks are offered: the Slides view and importing Claude decks.
   * Undefined while that is not known yet.
   */
  decks: boolean | undefined;
  fitOnLoad?: boolean;
  onReady?: (editor: GraphicsEditor, finishText: () => void) => void;
  /** Where artifacts' pictures go; the static file service unless a test says. */
  images?: ArtifactImageStore;
}) {
  const measurement = createCanvasTextMeasurer();
  onCleanup(measurement.dispose);
  const options = { measureText: measurement.measure };
  const backend = props.doc
    ? createLoroGraphicsBackendFromDoc(
        props.doc,
        readSharedCanvas(props.doc).document.rootId,
        () => {
          const state = props.session?.state();
          return (
            props.canEdit &&
            !props.isEmbedded &&
            (!state || (state.t === 'ready' && state.doc === props.doc))
          );
        }
      )
    : undefined;
  if (backend) onCleanup(backend.dispose);
  // Library edits staged here land in the editor's next commit, so a change to
  // the scene and the styles it brings are one step of history.
  let staged: readonly ArtifactLibraryEdit[] = [];
  const editor = backend
    ? createGraphicsEditorFromBackend(
        {
          ...backend,
          commit: (next) => {
            const edits = staged;
            staged = [];
            backend.commit(next, edits);
          },
        },
        options
      )
    : createGraphicsEditor(props.initial.document, options);
  onCleanup(editor.dispose);
  const presence =
    backend && props.session
      ? createCanvasPresence(
          editor,
          props.session,
          backend.getClock,
          props.displayName ?? (() => 'Someone')
        )
      : undefined;
  let finishText = () => {};
  props.onReady?.(editor, () => finishText());
  const [artifactLibrary, setArtifactLibrary] = createSignal(
    backend?.artifactLibrary.read() ?? NO_ARTIFACT_LIBRARY
  );
  if (backend)
    onCleanup(
      backend.artifactLibrary.subscribe(() =>
        setArtifactLibrary(backend.artifactLibrary.read())
      )
    );
  const component = createArtifactComponents(editor);
  // Read once: a slide added later does not turn a board into a deck.
  const opensOnSlides = !!props.deck || initialMode(editor) === 'slides';
  /** Undefined while it waits to learn whether decks are offered. */
  const readOnlyMode = () =>
    props.isEmbedded ? 'canvas' : openingMode(opensOnSlides, props.decks);
  // A canvas that would open on its slides shows nothing until then.
  usePending(
    'canvas.decks_flag',
    () =>
      !props.isEmbedded &&
      !isTouchDevice() &&
      opensOnSlides &&
      props.decks === undefined
  );
  return (
    <ArtifactLibraryContext.Provider
      value={{
        library: artifactLibrary,
        // Read when used, so a change of access while open takes effect.
        get edit() {
          return backend && props.canEdit && !props.isEmbedded
            ? backend.artifactLibrary.edit
            : undefined;
        },
        get editWith() {
          if (!backend || !props.canEdit || props.isEmbedded) return undefined;
          return (
            edits: readonly ArtifactLibraryEdit[],
            change: () => void
          ) => {
            staged = edits;
            try {
              change();
            } catch (error) {
              // A failed change takes its edits with it.
              staged = [];
              throw error;
            }
            // The change committed nothing: the edits stand on their own.
            for (const edit of staged) backend.artifactLibrary.edit(edit);
            staged = [];
          };
        },
        component,
        images: props.images ?? ARTIFACT_IMAGES,
      }}
    >
      <StaticMarkdownContext>
        <Show
          when={props.canEdit && !props.isEmbedded}
          fallback={
            <Show
              when={isTouchDevice()}
              fallback={
                <Switch>
                  <Match when={readOnlyMode() === 'slides'}>
                    <ReadOnlyDeckView
                      editor={editor}
                      fitOnLoad={props.fitOnLoad}
                      presence={presence}
                    />
                  </Match>
                  <Match when={readOnlyMode() === 'canvas'}>
                    <CanvasReadOnlyView
                      editor={editor}
                      fitOnLoad={props.fitOnLoad}
                      presence={presence}
                    />
                  </Match>
                </Switch>
              }
            >
              {/* Inside a document the canvas keeps its controls within the
                  embed and lets the document scroll; only a canvas open as
                  its own page takes the app's bottom chrome. */}
              <Show
                when={props.isEmbedded}
                fallback={
                  <MobileCanvasReadOnlyView
                    editor={editor}
                    fitOnLoad={props.fitOnLoad}
                    presence={presence}
                  />
                }
              >
                <MobileCanvasEmbeddedView
                  editor={editor}
                  fitOnLoad={props.fitOnLoad}
                  presence={presence}
                />
              </Show>
            </Show>
          }
        >
          <EditableCanvasNext
            documentId={props.documentId}
            editor={editor}
            presence={presence}
            measureText={measurement.measure}
            fitOnLoad={props.fitOnLoad}
            deck={props.deck}
            decks={props.decks}
            canEdit={() => props.canEdit}
            onFinishReady={(finish) => {
              finishText = finish;
            }}
          />
        </Show>
      </StaticMarkdownContext>
    </ArtifactLibraryContext.Provider>
  );
}

function EditableCanvasNext(props: {
  documentId: string;
  editor: GraphicsEditor;
  presence?: GraphicsPresence;
  measureText: TextMeasurer;
  fitOnLoad?: boolean;
  deck?: boolean;
  decks: boolean | undefined;
  canEdit: () => boolean;
  onFinishReady: (finish: () => void) => void;
}) {
  const editor = props.editor;
  const state = createCanvasState(editor, props.measureText);
  observeObjectSnapping(editor, props.documentId);
  const assets = createAssetState(state, canvasAssetSource);
  const insert = createCanvasInsertState(editor.getCamera);
  const { openWithSplit } = useSplitLayout();
  const resolveAppLink = useMacroMentionLinkResolver();
  let viewport: HTMLElement | undefined;
  const center = () =>
    screenToWorld(editor.getCamera(), {
      x: (viewport?.clientWidth ?? 800) / 2,
      y: (viewport?.clientHeight ?? 600) / 2,
    });
  const clipboard = createCanvasClipboard(
    editor,
    state.setNotice,
    (text, html) => {
      const link = resolvePastedMacroAppUrl(text, resolveAppLink);
      if (link?.id && link.block) {
        assets.document(
          { id: link.id, name: 'Document', fileType: link.block },
          center()
        );
        return;
      }
      state.text.insert(importTextClipboard(text, html), center());
      state.chooseTool('select');
    },
    (files) => {
      fireAndForget(assets.files(files, center()), 'canvas-assets');
    },
    { canvasId: props.documentId, center }
  );
  const artifacts = useArtifactLibrary();
  const opensOnSlides = !!props.deck || initialMode(editor) === 'slides';
  const [chosen, setMode] = createSignal<CanvasMode>();
  /** Undefined while it waits to learn whether decks are offered. */
  const mode = (): CanvasMode | undefined =>
    props.decks === false
      ? 'canvas'
      : (chosen() ?? openingMode(opensOnSlides, props.decks));
  let disposed = false;
  let cancelDecksWait: (() => void) | undefined;
  onCleanup(() => {
    disposed = true;
    cancelDecksWait?.();
  });
  const importer = createArtifactImport(state, {
    uploadImage: (file) =>
      artifacts.images?.upload(file) ?? Promise.resolve(undefined),
    library: artifacts.library,
    decks: async () => {
      if (props.decks !== undefined) return props.decks;
      if (disposed) return false;
      // A deck picked before PostHog answers waits for it: loading is not off.
      // The answer comes from the wait itself: PostHog sets it in a
      // transition, which may not have committed it when the wait resumes.
      const known = until(() =>
        props.decks === undefined ? undefined : { offered: props.decks }
      );
      cancelDecksWait = known.dispose;
      const answer = await known.catch(() => undefined);
      cancelDecksWait = undefined;
      return answer?.offered === true;
    },
    editWith: () => artifacts.editWith,
  });
  /** Bring in a Claude project: a deck opens as slides, a design on the board. */
  const importProject = async (files: File[]) => {
    const result = await importer.importFiles(files);
    if (result.isErr()) {
      toast.alert(importFailureMessage(result.error));
      return false;
    }
    const { value, leftOut } = result.value;
    toast.success(
      value.kind === 'deck'
        ? `Imported ${value.artifacts.length} slides`
        : `Imported ${value.artifacts.length} artboards`
    );
    if (leftOut.length)
      toast.alert(`Too large to import: ${leftOut.join(', ')}`);
    setMode(value.kind === 'deck' ? 'slides' : 'canvas');
    return true;
  };
  const [attachScope, scopeId] = useHotkeyDOMScope('canvas-next');
  registerCanvasNextHotkeys(
    scopeId,
    state,
    clipboard,
    props.canEdit,
    insert.open
  );
  props.onFinishReady(state.text.finish);
  onCleanup(() => {
    state.text.finish();
    state.inspector.cancel();
    state.text.cancel();
    state.eraser.cancel();
    state.connector.interaction.cancel();
    state.embeds.exit();
    assets.cancelPending();
    editor.cancelShape();
    editor.cancelTransform();
    props.onFinishReady(() => {});
  });
  // Both compositions take the same inputs; only the layout around the scene
  // differs by device.
  const view: CanvasViewProps = {
    get fitOnLoad() {
      return props.fitOnLoad;
    },
    state,
    get presence() {
      return props.presence;
    },
    scopeId,
    embedView: CanvasBlockEmbed,
    assets,
    insert,
    onViewport: (element) => {
      viewport = element;
    },
    onOpenDocument: async (item) => {
      try {
        const fileType =
          item.fileType === 'unknown'
            ? (await fetchDocumentMetadata(item.documentId)).fileType
            : item.fileType;
        openWithSplit(
          {
            id: item.documentId,
            type: resolveBlockAlias(fileTypeToBlockName(fileType)),
          },
          { activate: true }
        );
      } catch {
        state.setNotice('Could not open this document');
      }
    },
    clipboard,
    attachScope,
  };
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <Switch>
          <Match when={mode() === 'slides'}>
            <SlidesView
              editor={editor}
              editable={props.canEdit()}
              startDeck={props.deck}
              onMode={setMode}
              importing={importer.busy()}
              onImport={(files) =>
                fireAndForget(importProject(files), 'canvas-artifact-import')
              }
              onRefused={(message) => toast.alert(message)}
            />
          </Match>
          <Match when={mode() === 'canvas'}>
            <CanvasView
              {...view}
              onMode={props.decks ? setMode : undefined}
              importing={importer.busy()}
              onImport={importProject}
            />
          </Match>
        </Switch>
      }
    >
      <MobileCanvasView {...view} />
    </Show>
  );
}
