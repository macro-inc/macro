import type { ShapeViewProps } from '@macro-inc/graphics/solid';
import { Show } from 'solid-js';
import { ArtifactFrame } from './artifact-frame';

/**
 * Below this width on screen an artifact shows a plain tile instead of running,
 * unless the canvas holds few: a zoomed-out canvas of hundreds of artboards
 * would otherwise start every one.
 */
const LIVE_MIN_SCREEN_WIDTH = 120;

export function CanvasArtifactView(
  props: ShapeViewProps<'artifact'> & {
    active: boolean;
    onEnter: () => void;
    onExit: () => void;
    onPresent: () => void;
    /** Run however small it is on screen, on a canvas of few artifacts. */
    alwaysLive?: boolean;
    /** Open the artifact to change its contents; absent where that is not offered. */
    onEdit?: () => void;
  }
) {
  const title = () => props.item.geometry.title || 'Artifact';
  const live = () =>
    props.active ||
    props.alwaysLive ||
    props.item.geometry.width * props.scale >= LIVE_MIN_SCREEN_WIDTH;

  return (
    <div
      data-canvas-artifact={props.item.id}
      data-canvas-embed-active={props.active ? props.item.id : undefined}
      class="group relative size-full overflow-hidden bg-panel"
      onDblClick={(event) => {
        if (props.active) return;
        event.stopPropagation();
        props.onEnter();
      }}
      style={{
        opacity: props.item.appearance.opacity ?? 1,
        'border-radius': `${props.item.appearance.cornerRadius ?? 0}px`,
        border: `${props.item.appearance.strokeWidth ?? 0}px solid ${props.item.appearance.stroke}`,
        'box-sizing': 'border-box',
      }}
    >
      <Show
        when={live()}
        fallback={
          <div
            class="size-full bg-edge-muted"
            data-canvas-artifact-tile
            role="img"
            aria-label={title()}
          />
        }
      >
        <ArtifactFrame
          html={props.item.geometry.html}
          title={title()}
          designWidth={props.item.geometry.designWidth}
          designHeight={props.item.geometry.designHeight}
          interactive={props.active}
          still
          onKey={(key) => {
            if (key === 'Escape' && props.active) props.onExit();
          }}
        />
      </Show>
      <div class="absolute right-2 top-2 flex items-center gap-1 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 touch:opacity-100">
        <Show when={!props.active && props.onEdit}>
          {(onEdit) => (
            <button
              type="button"
              class="menu-surface rounded px-2 py-1 text-xs text-accent hover:bg-hover"
              data-canvas-artifact-edit
              onClick={(event) => {
                event.stopPropagation();
                onEdit()();
              }}
            >
              Edit
            </button>
          )}
        </Show>
        <button
          type="button"
          class="menu-surface rounded px-2 py-1 text-xs text-accent hover:bg-hover"
          onClick={(event) => {
            event.stopPropagation();
            if (props.active) props.onExit();
            else props.onEnter();
          }}
        >
          {props.active ? 'Done' : 'Interact'}
        </button>
        <button
          type="button"
          class="menu-surface rounded px-2 py-1 text-xs text-accent hover:bg-hover"
          onClick={(event) => {
            event.stopPropagation();
            props.onPresent();
          }}
        >
          Present
        </button>
      </div>
    </div>
  );
}
