/**
 * The Animations tab: PowerPoint's animation gallery (entrance, emphasis,
 * exit, and motion path effects), effect options, Add Animation, the
 * Animation Pane, timing, reordering, and preview.
 */

import type {
  AnimationClass,
  AnimationOutline,
  AnimationStart,
} from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import Star from '@icon/system/fill/star-fill.svg';
import ArrowDown from '@icon/system/regular/arrow-down.svg';
import ArrowUp from '@icon/system/regular/arrow-up.svg';
import ListNumbers from '@icon/system/regular/list-numbers.svg';
import Play from '@icon/system/regular/play.svg';
import Plus from '@icon/system/regular/plus.svg';
import Sliders from '@icon/system/regular/sliders-horizontal.svg';
import { For, type JSX, Show } from 'solid-js';
import {
  CLASS_LABELS,
  EFFECTS,
  effectInfo,
  effectLabel,
} from '../../core/animation-catalog';
import {
  NumberField,
  PopoverItem,
  PopoverLabel,
  RibbonGroup,
  RibbonPopover,
  RibbonStack,
  RibbonTextButton,
} from './controls';
import { useRibbon } from './ribbon';

const CLASS_COLORS: Record<string, string> = {
  entrance: '#3fa34d',
  emphasis: '#e2a400',
  exit: '#d64545',
  path: '#7a7a7a',
  media: '#7a7a7a',
  other: '#7a7a7a',
};

/** PowerPoint's colored star for an animation class. */
export function AnimationIcon(props: { class: string }) {
  return (
    <Show
      when={props.class !== 'path'}
      fallback={
        <svg viewBox="0 0 16 16" class="size-4" aria-hidden="true">
          <path
            d="M2 13 C6 13 6 3 13 3"
            fill="none"
            stroke={CLASS_COLORS.path}
            stroke-width="1.5"
            stroke-dasharray="2 1.5"
          />
          <circle cx="2" cy="13" r="1.6" fill="#3fa34d" />
          <circle cx="13" cy="3" r="1.6" fill="#d64545" />
        </svg>
      }
    >
      <Star class="size-4" style={{ color: CLASS_COLORS[props.class] }} />
    </Show>
  );
}

const START_LABELS: Record<AnimationStart, string> = {
  onClick: 'On Click',
  withPrevious: 'With Previous',
  afterPrevious: 'After Previous',
};

/** The effect gallery: None, then each class's effects. */
function Gallery(props: {
  current?: AnimationOutline;
  showNone: boolean;
  onPick: (cls: AnimationClass, effect: string) => void;
  testId: string;
}) {
  const groups = ['entrance', 'emphasis', 'exit', 'path'] as const;
  return (
    <div
      class="flex max-h-[70vh] w-[34rem] max-w-[calc(100vw-2rem)] flex-col gap-2 overflow-auto"
      data-testid={props.testId}
    >
      <Show when={props.showNone}>
        <div class="grid grid-cols-6 gap-1">
          <Tile
            label="None"
            testId="pptx-animation-none"
            onClick={() => props.onPick('entrance', 'none')}
            icon={<span class="size-4 rounded-full border border-edge" />}
          />
        </div>
      </Show>
      <For each={groups}>
        {(cls) => (
          <div>
            <PopoverLabel>{CLASS_LABELS[cls]}</PopoverLabel>
            <div class="grid grid-cols-6 gap-1">
              <For each={EFFECTS.filter((e) => e.class === cls)}>
                {(e) => (
                  <Tile
                    label={e.label}
                    active={
                      props.current?.class === e.class &&
                      props.current.effect === e.effect
                    }
                    testId={`pptx-animation-${e.class}-${e.effect}`}
                    onClick={() => props.onPick(e.class, e.effect)}
                    icon={<AnimationIcon class={e.class} />}
                  />
                )}
              </For>
            </div>
          </div>
        )}
      </For>
    </div>
  );
}

function Tile(props: {
  label: string;
  icon: JSX.Element;
  active?: boolean;
  testId?: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      class="flex h-14 flex-col items-center justify-center gap-1 rounded-md px-1 text-center text-[11px] text-ink leading-tight hover:bg-ink/5"
      classList={{ 'bg-accent-bg text-accent': props.active }}
      data-testid={props.testId}
      onClick={() => props.onClick()}
    >
      {props.icon}
      {props.label}
    </button>
  );
}

export function AnimationsTab() {
  const env = useRibbon();
  const c = env.commands;
  const ro = () => env.readonly();
  const anim = env.animation;
  const hasTarget = () => env.selection().length > 0;
  const current = () => {
    const i = anim.current();
    return i === undefined ? undefined : env.slide()?.animations?.[i];
  };
  /** The current animation and those of the same shape set (timing edits). */
  const indexes = () => anim.selected();
  const info = () => {
    const a = current();
    return a ? effectInfo(a.class, a.effect) : undefined;
  };
  const textShape = () => {
    const a = current();
    const shape = env.selection().find((s) => s.id === a?.shapeId);
    return shape?.textEditable && (shape.paragraphs?.length ?? 0) > 1
      ? shape
      : undefined;
  };
  return (
    <>
      <RibbonGroup label="Preview">
        <RibbonTextButton
          large
          aria-label="Preview"
          tooltip="Preview the slide's animations"
          data-testid="pptx-animation-preview"
          disabled={!env.slide()?.animations?.length}
          onClick={anim.preview}
        >
          <Play class="size-4" />
          Preview
        </RibbonTextButton>
      </RibbonGroup>
      <RibbonGroup label="Animation">
        <RibbonPopover
          large
          label="Animation styles"
          text={current() ? effectLabel(current()!) : 'Animations'}
          icon={<AnimationIcon class={current()?.class ?? 'entrance'} />}
          disabled={ro() || !hasTarget()}
          testId="pptx-animation-gallery"
          // The gallery keeps its columns; the row menus' width cap is not for it.
          class="max-w-[calc(100vw-1rem)]"
        >
          {(close) => (
            <Gallery
              current={current()}
              showNone
              testId="pptx-animation-gallery-panel"
              onPick={(cls, effect) => {
                close();
                fireAndForget(
                  c.animate(cls, effect, 'replace', anim.picked()),
                  'pptx-editor'
                );
              }}
            />
          )}
        </RibbonPopover>
        <RibbonPopover
          large
          label="Effect options"
          text="Effect Options"
          icon={<Sliders class="size-4" />}
          disabled={ro() || !current() || (!info()?.options && !textShape())}
          testId="pptx-animation-options"
        >
          {(close) => (
            <div class="flex min-w-56 flex-col">
              <Show when={info()?.options}>
                {(options) => (
                  <>
                    <PopoverLabel>Direction</PopoverLabel>
                    <For each={options()}>
                      {(o) => (
                        <PopoverItem
                          label={o.label}
                          active={
                            (current()?.direction ?? options()[0].value) ===
                            o.value
                          }
                          testId={`pptx-animation-option-${o.value}`}
                          onClick={() => {
                            close();
                            fireAndForget(
                              c.updateAnimations(indexes(), {
                                direction: o.value,
                              }),
                              'pptx-editor'
                            );
                          }}
                        />
                      )}
                    </For>
                  </>
                )}
              </Show>
              <Show when={textShape()}>
                {(shape) => (
                  <>
                    <PopoverLabel>Sequence</PopoverLabel>
                    <PopoverItem
                      label="As One Object"
                      testId="pptx-animation-sequence-object"
                      onClick={() => {
                        close();
                        fireAndForget(
                          c.setSequence(shape(), false),
                          'pptx-editor'
                        );
                      }}
                    />
                    <PopoverItem
                      label="By Paragraph"
                      testId="pptx-animation-sequence-paragraph"
                      onClick={() => {
                        close();
                        fireAndForget(
                          c.setSequence(shape(), true),
                          'pptx-editor'
                        );
                      }}
                    />
                  </>
                )}
              </Show>
            </div>
          )}
        </RibbonPopover>
      </RibbonGroup>
      <RibbonGroup label="Advanced Animation">
        <RibbonPopover
          large
          label="Add animation"
          text="Add Animation"
          icon={<Plus class="size-4" />}
          disabled={ro() || !hasTarget()}
          testId="pptx-animation-add"
          // The gallery keeps its columns; the row menus' width cap is not for it.
          class="max-w-[calc(100vw-1rem)]"
        >
          {(close) => (
            <Gallery
              showNone={false}
              testId="pptx-animation-add-panel"
              onPick={(cls, effect) => {
                close();
                fireAndForget(c.animate(cls, effect, 'add'), 'pptx-editor');
              }}
            />
          )}
        </RibbonPopover>
        <RibbonStack>
          <RibbonTextButton
            aria-label="Animation pane"
            variant={anim.pane() ? 'primary' : 'ghost'}
            aria-pressed={anim.pane()}
            data-testid="pptx-animation-pane-toggle"
            onClick={anim.togglePane}
          >
            <ListNumbers class="size-4" />
            Animation Pane
          </RibbonTextButton>
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup label="Timing">
        <RibbonStack>
          <label class="flex items-center gap-1 text-ink-muted text-xs">
            <span class="w-14">Start</span>
            <select
              class="h-7 rounded-md border border-edge-muted bg-input px-1 text-ink text-xs"
              data-testid="pptx-animation-start"
              disabled={ro() || !current()}
              value={current()?.start ?? 'onClick'}
              onChange={(e) =>
                fireAndForget(
                  c.updateAnimations(indexes(), {
                    start: e.currentTarget.value as AnimationStart,
                  }),
                  'pptx-editor'
                )
              }
            >
              <For each={Object.entries(START_LABELS)}>
                {([value, label]) => <option value={value}>{label}</option>}
              </For>
            </select>
          </label>
          <div class="flex items-center gap-1 text-ink-muted text-xs">
            <span class="w-14" aria-hidden="true">
              Duration
            </span>
            <NumberField
              label="Duration"
              unit="s"
              value={current() ? current()!.durationMs / 1000 : undefined}
              min={0.01}
              max={59}
              step={0.25}
              precision={2}
              width="4.5rem"
              disabled={ro() || !current() || current()!.durationMs === 0}
              testId="pptx-animation-duration"
              onCommit={(v) =>
                fireAndForget(
                  c.updateAnimations(indexes(), {
                    durationMs: Math.round(v * 1000),
                  }),
                  'pptx-editor'
                )
              }
            />
          </div>
          <div class="flex items-center gap-1 text-ink-muted text-xs">
            <span class="w-14" aria-hidden="true">
              Delay
            </span>
            <NumberField
              label="Delay"
              unit="s"
              value={current() ? current()!.delayMs / 1000 : undefined}
              min={0}
              max={59}
              step={0.25}
              precision={2}
              width="4.5rem"
              disabled={ro() || !current()}
              testId="pptx-animation-delay"
              onCommit={(v) =>
                fireAndForget(
                  c.updateAnimations(indexes(), {
                    delayMs: Math.round(v * 1000),
                  }),
                  'pptx-editor'
                )
              }
            />
          </div>
        </RibbonStack>
        <RibbonStack>
          <span class="px-1.5 text-ink-muted text-xs">Reorder Animation</span>
          <RibbonTextButton
            aria-label="Move earlier"
            tooltip="Move Earlier"
            data-testid="pptx-animation-earlier"
            disabled={ro() || (anim.current() ?? 0) === 0}
            onClick={() => {
              const i = anim.current();
              if (i === undefined) return;
              fireAndForget(
                c.moveAnimation(i, -1).then(() => anim.pick(i - 1)),
                'pptx-editor'
              );
            }}
          >
            <ArrowUp />
            Move Earlier
          </RibbonTextButton>
          <RibbonTextButton
            aria-label="Move later"
            tooltip="Move Later"
            data-testid="pptx-animation-later"
            disabled={
              ro() ||
              anim.current() === undefined ||
              anim.current()! >= (env.slide()?.animations?.length ?? 0) - 1
            }
            onClick={() => {
              const i = anim.current();
              if (i === undefined) return;
              fireAndForget(
                c.moveAnimation(i, 1).then(() => anim.pick(i + 1)),
                'pptx-editor'
              );
            }}
          >
            <ArrowDown />
            Move Later
          </RibbonTextButton>
        </RibbonStack>
      </RibbonGroup>
    </>
  );
}
