import '../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { UserContextProvider } from '@core/context/user';
import { attachGlobalDOMScope, useHotKeyRoot } from '@core/hotkey/hotkeys';
import { createScene, type GraphicsEditor } from '@macro-inc/graphics';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { DragDropProvider } from '@thisbeyond/solid-dnd';
import { LoroDoc } from 'loro-crdt';
import type { JSX } from 'solid-js';
import { render } from 'solid-js/web';
import { CanvasNextEditor } from '../canvas-next';
import type { ArtifactImageStore } from '../context/artifact-library';
import { createCanvasSeed } from '../core/collaboration';

declare global {
  interface Window {
    slidesFixture: {
      editor?: GraphicsEditor;
      /** Names of the pictures stored, in order. */
      uploads: string[];
      /** The canvas's shared styles, by name, as the document stores them. */
      styles: () => Readonly<Record<string, unknown>>;
    };
  }
}

/**
 * Pictures are kept in the page as data URLs, which an artifact's sandbox may
 * load, so the fixture needs no static file service.
 */
const pictures = new Map<string, string>();
const uploads: string[] = [];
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
    const id = crypto.randomUUID().replaceAll('-', '');
    pictures.set(id, await readDataUrl(file));
    uploads.push(file.name);
    return id;
  },
};

const initial = { version: 2, document: createScene([]) } as const;
const doc = new LoroDoc();
doc.import(createCanvasSeed(initial, 'slides-fixture'));
const editable = !new URLSearchParams(location.search).has('view');
window.slidesFixture = {
  uploads,
  styles: () => doc.getMap('artifactStyles').toJSON(),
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
                  fitOnLoad={false}
                  images={images}
                  onReady={(editor) => {
                    window.slidesFixture.editor = editor;
                  }}
                />
              </DragDropProvider>
            </UserContextProvider>
          </QueryClientProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </HotkeyRoot>
  ),
  document.getElementById('app')!
);
