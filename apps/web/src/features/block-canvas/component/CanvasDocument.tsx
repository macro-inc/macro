import { usePending } from '@app/observability/flow';
import { lazy } from '@core/util/lazy';
import {
  type Accessor,
  createResource,
  type JSX,
  Match,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import type { CanvasFile } from '../core/document-format';
import { type CanvasLoadResult, loadCanvasFile } from '../core/load-document';
import type { CanvasView } from '../core/view';
import { importCanvasMarkdown } from '../primitives/text-lexical';
import { CanvasSkeleton } from './CanvasSkeleton';

const CanvasNextDocument = lazy(() => import('../canvas-next-document'));

export type CanvasDocumentMethods = {
  exportCanvas: () => Promise<CanvasFile>;
  goToLocationFromParams: (params: Record<string, unknown>) => void;
};

export type CanvasDocumentProps = {
  documentId: string;
  file?: Blob;
  /** Backend-owned content is loaded from sync, without an object-storage seed. */
  shared?: boolean;
  canEdit: boolean;
  isNested?: boolean;
  /** Opened as a deck (the Slides block): it opens on its slides. */
  deck?: boolean;
  /**
   * Whether decks are offered: the Slides view and importing Claude decks.
   * Off keeps the canvas on its board. Undefined while that is not known yet;
   * a canvas that would open on its slides waits for it.
   */
  decks: boolean | undefined;
  view?: CanvasView;
  locationParams?: Record<string, string | string[] | undefined>;
  registerMethods?: (methods: Partial<CanvasDocumentMethods>) => void;
  children?: (content: JSX.Element, state: CanvasDocumentChrome) => JSX.Element;
};

export type CanvasDocumentChrome = {
  savedFile: Accessor<Blob | undefined>;
  location: () => { x: number; y: number; s: number };
};

export function CanvasDocument(props: CanvasDocumentProps) {
  return (
    <Show when={props.documentId} keyed>
      {(documentId) => (
        <CanvasDocumentLoader {...props} documentId={documentId} />
      )}
    </Show>
  );
}

function CanvasDocumentLoader(props: CanvasDocumentProps) {
  const [loaded] = createResource(
    () => ({ file: props.file, shared: props.shared }),
    async ({ file, shared }): Promise<CanvasLoadResult> => {
      if (shared)
        return {
          kind: 'next',
          file: {
            version: 2,
            document: {
              rootId: 'canvas-root',
              items: { 'canvas-root': { id: 'canvas-root', type: 'surface' } },
            },
          },
        };
      if (!file) return { kind: 'error', message: 'Canvas file unavailable' };
      try {
        return loadCanvasFile(
          JSON.parse(await file.text()),
          importCanvasMarkdown
        );
      } catch {
        return { kind: 'error', message: 'Could not read canvas file' };
      }
    }
  );
  usePending('canvas.parse', () => loaded.loading);
  return (
    <Show when={!loaded.loading} fallback={<CanvasSkeleton />}>
      <Switch>
        <Match when={loaded()?.kind === 'next' && loaded()} keyed>
          {(result) =>
            result.kind === 'next' && (
              <Suspense fallback={<CanvasSkeleton />}>
                <CanvasNextDocument {...props} initial={result.file} />
              </Suspense>
            )
          }
        </Match>
        <Match when={loaded()?.kind === 'error' && loaded()} keyed>
          {(result) =>
            result.kind === 'error' && (
              <div
                role="alert"
                class="flex size-full flex-col items-center justify-center gap-3 p-6 text-sm"
              >
                <p>{result.message}</p>
              </div>
            )
          }
        </Match>
      </Switch>
    </Show>
  );
}
