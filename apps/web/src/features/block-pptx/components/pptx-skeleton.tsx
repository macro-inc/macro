import {
  RIBBON_ROW_HEIGHT,
  RIBBON_TAB_ROW_HEIGHT,
} from '@core/component/OfficeRibbon/metrics';
import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

/** EditorFrame pads its top and left slots by 8px. */
const SLOT_PADDING = 8;
/** The editor's `STAGE_MARGIN` around a fitted slide. */
const STAGE_MARGIN = 32;
/** The ribbon: its tab row, command row and bottom border. */
const RIBBON_HEIGHT = RIBBON_TAB_ROW_HEIGHT + RIBBON_ROW_HEIGHT + 1;
/** The slide rail's `w-44`, its right border included. */
const RAIL_WIDTH = 176;
/** The notes panel (112px) and the status bar (24px) under the stage. */
const UNDER_STAGE_HEIGHT = 136;
const THUMBNAILS = Array.from({ length: 8 }, (_, i) => i);

/**
 * The presentation editor before its first slide paints, laid out like it:
 * ribbon, slide rail, the fitted slide, notes and status bar. Shown in place
 * of the editor while the file loads and over it until the first slide
 * paints, so the slide and rail don't move when it goes.
 */
export function PptxSkeleton(props: {
  /** Slide height / width; 16:9 until the deck's size is known. */
  aspect?: number;
}) {
  const ratio = () => 1 / (props.aspect ?? 9 / 16);
  return (
    <Skeleton.EditorFrame
      label="Opening presentation"
      delay={0}
      class="bg-page"
      top={
        <span
          class="flex w-full flex-col"
          style={{ height: `${RIBBON_HEIGHT - 2 * SLOT_PADDING}px` }}
        >
          <span
            class="flex items-start gap-5 px-2"
            style={{ height: `${RIBBON_TAB_ROW_HEIGHT - SLOT_PADDING}px` }}
          >
            <For each={[36, 40, 44, 52, 58, 64]}>
              {(width) => <Skeleton.Line size="xs" width={width} />}
            </For>
          </span>
          <Skeleton.Box radius="md" class="w-full flex-1" />
        </span>
      }
      left={
        <span
          class="flex h-full flex-col gap-2 pr-px"
          style={{ width: `${RAIL_WIDTH - 2 * SLOT_PADDING}px` }}
        >
          <span class="flex min-h-0 flex-1 flex-col gap-2 overflow-hidden">
            <For each={THUMBNAILS}>
              {(i) => (
                <span class="flex shrink-0 gap-1.5">
                  <span class="w-4 shrink-0" />
                  <span
                    class="flex min-w-0 flex-1"
                    data-part={i === 0 ? 'thumbnail' : undefined}
                  >
                    <Skeleton.Box radius="sm" aspect={ratio()} class="w-full" />
                  </span>
                </span>
              )}
            </For>
          </span>
          <Skeleton.Box radius="md" class="h-7 w-full" />
        </span>
      }
      canvas={
        // Out past the canvas slot's padding, to the editor's stage edges.
        <span class="-m-4 flex size-[calc(100%+2rem)] flex-col">
          <span
            class="flex min-h-0 flex-1 items-center justify-center"
            style={{ 'container-type': 'size' }}
          >
            <span
              class="flex shrink-0"
              data-part="slide"
              style={{
                width: `max(0px, min(100cqw - ${2 * STAGE_MARGIN}px, (100cqh - ${2 * STAGE_MARGIN}px) * ${ratio()}))`,
              }}
            >
              <Skeleton.Box radius="sm" aspect={ratio()} class="w-full" />
            </span>
          </span>
          <span
            class="flex shrink-0 flex-col justify-between px-3 pt-3 pb-1"
            style={{ height: `${UNDER_STAGE_HEIGHT}px` }}
          >
            <Skeleton.Text lines={2} size="xs" widths={[48, 192]} />
            <span class="flex justify-between">
              <Skeleton.Line size="xs" width={80} />
              <Skeleton.Line size="xs" width={112} />
            </span>
          </span>
        </span>
      }
    />
  );
}
