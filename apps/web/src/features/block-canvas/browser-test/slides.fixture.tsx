import '../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { UserContextProvider } from '@core/context/user';
import { attachGlobalDOMScope, useHotKeyRoot } from '@core/hotkey/hotkeys';
import {
  createScene,
  type GraphicsEditor,
  sortKeysBetween,
  translation,
} from '@macro-inc/graphics';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { DragDropProvider } from '@thisbeyond/solid-dnd';
import { LoroDoc } from 'loro-crdt';
import { createSignal, type JSX } from 'solid-js';
import { render } from 'solid-js/web';
import { CanvasNextEditor } from '../canvas-next';
import type { ArtifactImageStore } from '../context/artifact-library';
import { createCanvasSeed } from '../core/collaboration';
import { slideLayoutHtml } from '../core/slide-layouts';

declare global {
  interface Window {
    slidesFixture: {
      editor?: GraphicsEditor;
      /** Names of the pictures stored, in order. */
      uploads: string[];
      /** The id each picture was stored under, by name. */
      ids: Record<string, string>;
      /** With `?hold`, the names of the pictures waiting to be stored. */
      held: () => string[];
      /** Let a held picture be stored. */
      release: (name: string) => void;
      /** The canvas's shared styles, by name, as the document stores them. */
      styles: () => Readonly<Record<string, unknown>>;
      /** Answer whether decks are offered, as the flag does once it loads. */
      offerDecks: (offered: boolean) => void;
    };
  }
}

/**
 * Pictures are kept in the page as data URLs, which an artifact's sandbox may
 * load, so the fixture needs no static file service.
 */
const params = new URLSearchParams(location.search);
const pictures = new Map<string, string>();
const uploads: string[] = [];
const ids: Record<string, string> = {};
// `?hold` keeps each upload waiting until the test releases it, by name, so
// a test can change the slide while it uploads and end uploads in any order.
const holding = params.has('hold');
const waiting = new Map<string, () => void>();
const readDataUrl = (file: File) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
const images: ArtifactImageStore = {
  url: (id) => pictures.get(id) ?? '',
  sources: [],
  upload: async (file) => {
    if (holding)
      await new Promise<void>((resolve) => waiting.set(file.name, resolve));
    const id = crypto.randomUUID().replaceAll('-', '');
    pictures.set(id, await readDataUrl(file));
    uploads.push(file.name);
    ids[file.name] = id;
    return id;
  },
};

// `?slides=N` starts with N slides, for a viewer, who cannot add any.
const slideCount = Number(params.get('slides') ?? 0);
const orders = slideCount ? sortKeysBetween(null, null, slideCount) : [];
const initial = {
  version: 2,
  document: createScene(
    orders.map((presentOrder, index) => ({
      id: `slide-${index + 1}`,
      type: 'artifact' as const,
      placement: { parentId: 'scene-root', sortKey: presentOrder },
      transform: translation(index * 2080, 0),
      appearance: { fill: 'transparent', stroke: 'transparent' },
      geometry: {
        title: '',
        html: slideLayoutHtml('title', `slide-${index + 1}`).replace(
          '<h1>Title</h1>',
          `<h1>Slide ${index + 1}</h1>`
        ),
        width: 1920,
        height: 1080,
        designWidth: 1920,
        designHeight: 1080,
        presentOrder,
      },
    }))
  ),
} as const;
const doc = new LoroDoc();
doc.import(createCanvasSeed(initial, 'slides-fixture'));
const editable = !params.has('view');
// `?deck` opens it as the Slides block does.
const deck = params.has('deck');
// Decks are offered unless `?decks=off`; `?decks=pending` leaves that unknown
// until the test answers, as a flag that has not loaded yet does.
const [decks, setDecks] = createSignal<boolean | undefined>(
  params.get('decks') === 'pending' ? undefined : params.get('decks') !== 'off'
);
window.slidesFixture = {
  uploads,
  ids,
  held: () => [...waiting.keys()],
  release: (name) => {
    waiting.get(name)?.();
    waiting.delete(name);
  },
  styles: () => doc.getMap('artifactStyles').toJSON(),
  offerDecks: setDecks,
};

applyTheme('Macro Light');

/** The app's hotkey engine, which the Slides view's keys go through. */
function HotkeyRoot(props: { children: JSX.Element }) {
  useHotKeyRoot();
  return (
    <div
      ref={(element) => attachGlobalDOMScope(element)}
      style={{ width: '100vw', height: '100vh' }}
    >
      {props.children}
    </div>
  );
}

render(
  () => (
    <HotkeyRoot>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <QueryClientProvider client={queryClient}>
            <UserContextProvider>
              <DragDropProvider>
                <CanvasNextEditor
                  documentId="slides-fixture"
                  initial={initial}
                  doc={doc}
                  canEdit={editable}
                  deck={deck}
                  decks={decks()}
                  fitOnLoad={false}
                  images={images}
                  onReady={(editor) => {
                    window.slidesFixture.editor = editor;
                  }}
                />
                <ToastRegion />
              </DragDropProvider>
            </UserContextProvider>
          </QueryClientProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </HotkeyRoot>
  ),
  document.getElementById('app')!
);
