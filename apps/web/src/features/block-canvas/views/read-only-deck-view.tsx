import { createSignal, Show } from 'solid-js';
import {
  type CanvasMode,
  CanvasModeTabs,
} from '../components/canvas-mode-tabs';
import { CanvasReadOnlyView } from './canvas-read-only-view';
import type { CanvasReadOnlyViewProps } from './shared/canvas-read-only-parts';
import { SlidesView } from './slides-view';

/**
 * A deck for someone who can only view it, on desktop: its slides to look
 * through and present, and the board behind them.
 */
export function ReadOnlyDeckView(props: CanvasReadOnlyViewProps) {
  const [mode, setMode] = createSignal<CanvasMode>('slides');
  return (
    <Show
      when={mode() === 'canvas'}
      fallback={
        <SlidesView editor={props.editor} editable={false} onMode={setMode} />
      }
    >
      <div class="relative size-full">
        <CanvasReadOnlyView
          editor={props.editor}
          fitOnLoad={props.fitOnLoad}
          presence={props.presence}
        />
        <div class="absolute left-4 top-4 z-30 rounded-xl border border-edge-muted bg-surface p-1 shadow-lg">
          <CanvasModeTabs mode="canvas" onMode={setMode} />
        </div>
      </div>
    </Show>
  );
}
