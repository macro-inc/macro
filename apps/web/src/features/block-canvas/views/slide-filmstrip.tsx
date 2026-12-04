import CopyIcon from '@icon/system/regular/copy.svg';
import Plus from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import type { ArtifactItem } from '@macro-inc/graphics';
import { Button } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { slideTitle } from '../core/slide-document';
import { ArtifactFrame } from './artifact-frame';

const THUMBNAIL_HEIGHT = 72;
const DRAG_TYPE = 'application/x-macro-slide';

/**
 * The deck's slides in order along the bottom: pick one to edit, drag to
 * reorder, and copy or remove the one picked.
 */
export function SlideFilmstrip(props: {
  slides: readonly ArtifactItem[];
  currentId: string | undefined;
  editable: boolean;
  onSelect: (id: string) => void;
  onMove: (id: string, to: number) => void;
  onDuplicate: (id: string) => void;
  onRemove: (id: string) => void;
  onAdd: () => void;
}) {
  let list!: HTMLDivElement;
  // Where a dragged slide would land, as an index among the slides.
  const [dropAt, setDropAt] = createSignal<number>();

  const focusSlide = (id: string) =>
    list
      .querySelector<HTMLElement>(`[data-slide-thumbnail="${CSS.escape(id)}"]`)
      ?.focus();

  const step = (from: string, delta: number) => {
    const index = props.slides.findIndex((item) => item.id === from);
    const next = props.slides[index + delta];
    if (!next) return;
    props.onSelect(next.id);
    focusSlide(next.id);
  };

  return (
    <div
      class="flex h-full items-center gap-3 overflow-x-auto overscroll-x-contain px-4 py-3"
      role="listbox"
      aria-label="Slides"
      aria-orientation="horizontal"
      ref={list}
      onDragLeave={(event) => {
        if (!list.contains(event.relatedTarget as Node | null))
          setDropAt(undefined);
      }}
    >
      <For each={props.slides}>
        {(item, index) => {
          const width = () =>
            (THUMBNAIL_HEIGHT * item.geometry.designWidth) /
            item.geometry.designHeight;
          const selected = () => item.id === props.currentId;
          return (
            <div
              class="group relative flex shrink-0 items-start gap-1.5"
              onDragOver={(event) => {
                if (
                  !props.editable ||
                  !event.dataTransfer?.types.includes(DRAG_TYPE)
                )
                  return;
                event.preventDefault();
                const rect = event.currentTarget.getBoundingClientRect();
                const after = event.clientX > rect.left + rect.width / 2;
                setDropAt(index() + (after ? 1 : 0));
              }}
              onDrop={(event) => {
                const id = event.dataTransfer?.getData(DRAG_TYPE);
                const at = dropAt();
                setDropAt(undefined);
                if (!id || at === undefined) return;
                event.preventDefault();
                const from = props.slides.findIndex((slide) => slide.id === id);
                if (from === -1) return;
                props.onMove(id, at > from ? at - 1 : at);
              }}
            >
              <Show when={dropAt() === index()}>
                <span class="absolute -left-2 top-0 h-full w-0.5 rounded bg-accent" />
              </Show>
              <span class="w-4 pt-1 text-right text-[10px] tabular-nums text-ink-muted">
                {index() + 1}
              </span>
              <div
                role="option"
                tabIndex={selected() ? 0 : -1}
                aria-selected={selected()}
                aria-label={`Slide ${index() + 1}${slideTitle(item.geometry.html) ? `: ${slideTitle(item.geometry.html)}` : ''}`}
                data-slide-thumbnail={item.id}
                draggable={props.editable}
                class="relative overflow-hidden rounded-md bg-[white] outline-none ring-offset-2 ring-offset-panel focus-visible:ring-2 focus-visible:ring-edge-focus"
                classList={{
                  'ring-2 ring-ink': selected(),
                  'ring-1 ring-edge-muted not-touch:hover:ring-ink-muted':
                    !selected(),
                }}
                style={{
                  width: `${width()}px`,
                  height: `${THUMBNAIL_HEIGHT}px`,
                }}
                onClick={() => props.onSelect(item.id)}
                onDragStart={(event) => {
                  event.dataTransfer?.setData(DRAG_TYPE, item.id);
                  if (event.dataTransfer)
                    event.dataTransfer.effectAllowed = 'move';
                }}
                onDragEnd={() => setDropAt(undefined)}
                onKeyDown={(event) => {
                  if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
                    event.preventDefault();
                    if (event.altKey && props.editable)
                      props.onMove(
                        item.id,
                        Math.min(index() + 1, props.slides.length - 1)
                      );
                    else step(item.id, 1);
                  } else if (
                    event.key === 'ArrowLeft' ||
                    event.key === 'ArrowUp'
                  ) {
                    event.preventDefault();
                    if (event.altKey && props.editable)
                      props.onMove(item.id, Math.max(index() - 1, 0));
                    else step(item.id, -1);
                  } else if (
                    props.editable &&
                    (event.key === 'Delete' || event.key === 'Backspace')
                  ) {
                    event.preventDefault();
                    event.stopPropagation();
                    props.onRemove(item.id);
                  }
                }}
              >
                <ArtifactFrame
                  html={item.geometry.html}
                  title={`Slide ${index() + 1}`}
                  designWidth={item.geometry.designWidth}
                  designHeight={item.geometry.designHeight}
                  interactive={false}
                  still
                />
              </div>
              <Show when={props.editable && selected()}>
                <div class="absolute bottom-1 right-1 flex gap-0.5">
                  <Button
                    variant="secondary"
                    size="icon-xs"
                    aria-label="Duplicate slide"
                    tooltip="Duplicate slide"
                    onClick={() => props.onDuplicate(item.id)}
                  >
                    <CopyIcon class="size-3" />
                  </Button>
                  <Button
                    variant="secondary"
                    size="icon-xs"
                    aria-label="Delete slide"
                    tooltip="Delete slide"
                    onClick={() => props.onRemove(item.id)}
                  >
                    <TrashIcon class="size-3" />
                  </Button>
                </div>
              </Show>
            </div>
          );
        }}
      </For>
      <Show when={dropAt() === props.slides.length}>
        <span class="h-full w-0.5 shrink-0 rounded bg-accent" />
      </Show>
      <Show when={props.editable}>
        <Button
          variant="ghost"
          size="icon-md"
          class="shrink-0"
          aria-label="Add slide"
          tooltip="Add slide"
          onClick={props.onAdd}
        >
          <Plus class="size-4" />
        </Button>
      </Show>
    </div>
  );
}
