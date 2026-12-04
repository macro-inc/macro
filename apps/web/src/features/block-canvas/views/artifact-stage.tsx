import type { ArtifactItem } from '@macro-inc/graphics';
import { createMemo, createSignal, onCleanup, onMount, Show } from 'solid-js';
import { TextFormatToolbar } from '../components/text-format-toolbar';
import type { ArtifactEditing } from '../primitives/create-artifact-editing';
import { ArtifactFrame } from './artifact-frame';

/** Room kept between the artifact and the stage's edges. */
const STAGE_PADDING = 40;
/** The text toolbar's height, and its gap above what it formats. */
const TOOLBAR_HEIGHT = 36;
const TOOLBAR_GAP = 8;
const TOOLBAR_WIDTH = 420;

/**
 * One artifact, scaled to fit the room it has, centred with rounded corners
 * and a shadow. With
 * `editing`, the person picks and retypes its elements, and the text toolbar
 * floats over picked text.
 */
export function ArtifactStage(props: {
  item: ArtifactItem;
  editing?: ArtifactEditing;
  /** A navigation key pressed in a frame that is only being looked at. */
  onKey?: (key: string) => void;
}) {
  let area!: HTMLDivElement;
  const [room, setRoom] = createSignal({ width: 0, height: 0 });

  onMount(() => {
    const sizes = new ResizeObserver(([entry]) => {
      if (!entry) return;
      setRoom({
        width: Math.max(0, entry.contentRect.width - STAGE_PADDING * 2),
        height: Math.max(0, entry.contentRect.height - STAGE_PADDING * 2),
      });
    });
    sizes.observe(area);
    onCleanup(() => sizes.disconnect());
  });

  const fitted = createMemo(() => {
    const { designWidth, designHeight } = props.item.geometry;
    const scale = Math.max(
      0,
      Math.min(room().width / designWidth, room().height / designHeight)
    );
    return {
      width: designWidth * scale,
      height: designHeight * scale,
      scale,
    };
  });

  /** Where the text toolbar sits: above the picked text, else below it. */
  const toolbar = createMemo(() => {
    const editing = props.editing;
    const picked = editing?.picked();
    if (!editing || !picked || picked.imported) return undefined;
    if (!picked.editable && !editing.typing()) return undefined;

    const { scale, width } = fitted();
    const top = picked.rect.y * scale - TOOLBAR_HEIGHT - TOOLBAR_GAP;
    return {
      picked,
      left: Math.max(0, Math.min(picked.rect.x * scale, width - TOOLBAR_WIDTH)),
      top:
        top >= -STAGE_PADDING + 4
          ? top
          : (picked.rect.y + picked.rect.height) * scale + TOOLBAR_GAP,
    };
  });

  return (
    <div
      ref={area}
      class="relative min-h-0 min-w-0 flex-1 overflow-hidden"
      data-slides-stage
    >
      <div class="absolute inset-0 grid place-items-center">
        <div
          class="relative rounded-lg bg-[white] shadow-[0_1px_3px_rgb(0_0_0/0.12),0_8px_32px_rgb(0_0_0/0.12)]"
          style={{
            width: `${fitted().width}px`,
            height: `${fitted().height}px`,
          }}
        >
          {/* Rounded inside its own box: the text toolbar can float past the edge. */}
          <div class="absolute inset-0 overflow-hidden rounded-lg">
            <ArtifactFrame
              html={props.item.geometry.html}
              inPlace={props.editing?.inPlace()}
              reload={props.editing?.reloads()}
              title={props.item.geometry.title || 'Slide'}
              designWidth={props.item.geometry.designWidth}
              designHeight={props.item.geometry.designHeight}
              interactive
              eager
              still
              editing={!!props.editing?.kind()}
              onEdit={props.editing?.onEdit}
              onCommands={props.editing?.connect}
              onKey={props.onKey}
            />
          </div>
          <Show when={toolbar()}>
            {(place) => (
              <div
                class="pointer-events-none absolute z-10"
                style={{
                  left: `${place().left}px`,
                  top: `${place().top}px`,
                }}
              >
                <TextFormatToolbar
                  tag={place().picked.tag}
                  typing={!!props.editing?.typing()}
                  styles={place().picked.styles}
                  onTextStyle={(tag) => props.editing?.retag(tag)}
                  onFormat={(command) => props.editing?.format(command)}
                  onStyle={(property, value) =>
                    props.editing?.setStyle(property, value)
                  }
                  onEditText={() => props.editing?.startTyping()}
                />
              </div>
            )}
          </Show>
        </div>
      </div>
      <span
        class="pointer-events-none absolute bottom-2 right-3 text-[10px] tabular-nums text-ink-muted"
        data-testid="slides-zoom"
      >
        {Math.round(fitted().scale * 100)}%
      </span>
    </div>
  );
}
