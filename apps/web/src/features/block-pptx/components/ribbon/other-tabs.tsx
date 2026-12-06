/**
 * The Design, Slide Show, View, and Shape Format tabs.
 */

import type { TransitionKind } from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowDown from '@icon/system/regular/arrow-down.svg';
import ArrowUp from '@icon/system/regular/arrow-up.svg';
import ArrowsOut from '@icon/system/regular/arrows-out.svg';
import EyeSlash from '@icon/system/regular/eye-slash.svg';
import GearSix from '@icon/system/regular/gear-six.svg';
import GridFour from '@icon/system/regular/grid-four.svg';
import Layout from '@icon/system/regular/layout.svg';
import MagnifyingGlassMinus from '@icon/system/regular/magnifying-glass-minus.svg';
import MagnifyingGlassPlus from '@icon/system/regular/magnifying-glass-plus.svg';
import Notepad from '@icon/system/regular/notepad.svg';
import PaintBrushBroad from '@icon/system/regular/paint-brush-broad.svg';
import PaintBucket from '@icon/system/regular/paint-bucket.svg';
import Palette from '@icon/system/regular/palette.svg';
import PenNib from '@icon/system/regular/pen-nib.svg';
import Play from '@icon/system/regular/play.svg';
import Presentation from '@icon/system/regular/presentation.svg';
import ProjectorScreen from '@icon/system/regular/projector-screen.svg';
import Rectangle from '@icon/system/regular/rectangle.svg';
import Ruler from '@icon/system/regular/ruler.svg';
import ShapesIcon from '@icon/system/regular/shapes.svg';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import Stack from '@icon/system/regular/stack.svg';
import { For, Show } from 'solid-js';
import { boxOf } from '../../core/geometry';
import { swatchCss } from '../../core/palette';
import { GRID_SPACINGS } from '../../core/rulers';
import { unionBounds } from '../../core/selection';
import { COLOR_SETS, type ColorSet, FONT_PAIRS } from '../../core/themes';
import { GuidesIcon } from '../guides';
import {
  ColorPicker,
  NumberField,
  PopoverItem,
  PopoverLabel,
  PopoverRow,
  PopoverSeparator,
  RibbonButton,
  RibbonGroup,
  RibbonPopover,
  RibbonRow,
  RibbonStack,
  RibbonTextButton,
  SizeFields,
} from './controls';
import { SlideSizeGroup } from './deck-setup-controls';
import { ShapeEffectsMenu, TextEffectsMenu } from './effects-menu';
import { ArrangeMenu, FillMenu, OutlineMenu } from './home-tab';
import { useRibbon } from './ribbon';
import { ShapeGallery } from './shape-gallery';
import { EditShapeMenu, MergeShapesMenu } from './shape-geometry-menus';

export function DesignTab() {
  const env = useRibbon();
  const ro = () => env.readonly();
  return (
    <>
      <RibbonGroup label="Variants" icon={<Palette />}>
        <RibbonPopover
          large
          label="Theme colors"
          text="Colors"
          icon={
            <span class="flex gap-px">
              <For each={accentsOf(env)}>
                {(css) => (
                  <span
                    class="h-3 w-1 rounded-sm"
                    style={{ background: css }}
                  />
                )}
              </For>
            </span>
          }
          disabled={ro()}
          testId="pptx-theme-colors"
        >
          {(close) => (
            <div class="flex max-h-[60vh] min-w-64 flex-col overflow-y-auto">
              <For each={COLOR_SETS}>
                {(colorSet) => (
                  <PopoverRow
                    active={isCurrentSet(env, colorSet)}
                    testId={`pptx-theme-colors-${colorSet.name}`}
                    onClick={() => {
                      close();
                      fireAndForget(
                        env.commands.setThemeColors(
                          colorSet.colors,
                          colorSet.name
                        ),
                        'pptx-editor'
                      );
                    }}
                  >
                    <span class="flex gap-px">
                      <For
                        each={[
                          'dk2',
                          'lt2',
                          'accent1',
                          'accent2',
                          'accent3',
                          'accent4',
                          'accent5',
                          'accent6',
                        ]}
                      >
                        {(slot) => (
                          <span
                            class="size-3 border border-edge-muted"
                            style={{ background: `#${colorSet.colors[slot]}` }}
                          />
                        )}
                      </For>
                    </span>
                    {colorSet.name}
                  </PopoverRow>
                )}
              </For>
            </div>
          )}
        </RibbonPopover>
        <RibbonPopover
          large
          label="Theme fonts"
          text="Fonts"
          icon={<span class="font-serif text-sm leading-none">Aa</span>}
          disabled={ro()}
          testId="pptx-theme-fonts"
        >
          {(close) => (
            <div class="flex max-h-[60vh] min-w-64 flex-col overflow-y-auto">
              <For each={FONT_PAIRS}>
                {(pair) => (
                  <PopoverRow
                    active={
                      env.deck()?.themeFonts?.major === pair.major &&
                      env.deck()?.themeFonts?.minor === pair.minor
                    }
                    testId={`pptx-theme-fonts-${pair.name}`}
                    onClick={() => {
                      close();
                      fireAndForget(
                        env.commands.setThemeFonts(
                          pair.major,
                          pair.minor,
                          pair.name
                        ),
                        'pptx-editor'
                      );
                    }}
                  >
                    <span class="flex flex-col">
                      <span class="text-ink-muted text-xs">{pair.name}</span>
                      <span
                        class="text-base"
                        style={{ 'font-family': `"${pair.major}", serif` }}
                      >
                        {pair.major}
                      </span>
                      <span
                        class="text-xs"
                        style={{ 'font-family': `"${pair.minor}", sans-serif` }}
                      >
                        {pair.minor}
                      </span>
                    </span>
                  </PopoverRow>
                )}
              </For>
            </div>
          )}
        </RibbonPopover>
        <RibbonPopover
          large
          label="Background color"
          text="Background"
          icon={<PaintBucket />}
          disabled={ro()}
          testId="pptx-background"
        >
          {(close) => (
            <div class="flex flex-col gap-1">
              <ColorPicker
                themeGrid={env.themeGrid()}
                standard={env.standardColors}
                noneLabel="Reset to layout background"
                onPick={(v) => {
                  close();
                  fireAndForget(
                    env.commands.setBackground(
                      v ? { kind: 'solid', color: v } : null
                    ),
                    'pptx-editor'
                  );
                }}
              />
            </div>
          )}
        </RibbonPopover>
      </RibbonGroup>
      <SlideSizeGroup>
        <RibbonTextButton
          large
          aria-label="Format background"
          disabled={ro()}
          onClick={() => env.openFormatPane('background')}
        >
          <PaintBrushBroad />
          Format Background
        </RibbonTextButton>
      </SlideSizeGroup>
    </>
  );
}

/** Whether the deck's accents are exactly `colorSet`'s. */
function isCurrentSet(
  env: ReturnType<typeof useRibbon>,
  colorSet: ColorSet
): boolean {
  const accents = accentsOf(env);
  return (
    accents.length === 6 &&
    accents.every(
      (css, i) =>
        css.replace('#', '').toUpperCase() === colorSet.colors[`accent${i + 1}`]
    )
  );
}

/** The deck's accent colors, for small previews. */
function accentsOf(env: ReturnType<typeof useRibbon>): string[] {
  return (env.deck()?.themeColors ?? [])
    .filter(([slot]) => slot.startsWith('accent'))
    .map(([, css]) => css);
}

export function SlideShowTab() {
  const env = useRibbon();
  return (
    <>
      <RibbonGroup label="Start Slide Show" icon={<Play />}>
        <RibbonTextButton
          large
          aria-label="From beginning"
          tooltip="From beginning (F5)"
          data-testid="pptx-present-start"
          onClick={() => env.present(false)}
        >
          <Play class="size-4" />
          From beginning
        </RibbonTextButton>
        <RibbonTextButton
          large
          aria-label="From current slide"
          tooltip="From current slide (⇧F5)"
          onClick={() => env.present(true)}
        >
          <ProjectorScreen class="size-4" />
          From current slide
        </RibbonTextButton>
        <RibbonTextButton
          large
          aria-label="Presenter view"
          tooltip="Presenter view: notes, next slide, and timer here; the show in a separate window (⌥F5)"
          data-testid="pptx-present-presenter"
          onClick={() => env.present(true, true)}
        >
          <Presentation class="size-4" />
          Presenter view
        </RibbonTextButton>
      </RibbonGroup>
      <RibbonGroup label="Set Up" icon={<EyeSlash />}>
        <RibbonTextButton
          large
          aria-label="Hide slide"
          disabled={env.readonly()}
          onClick={() => {
            const s = env.slide();
            if (s) fireAndForget(env.commands.toggleHidden(s), 'pptx-editor');
          }}
        >
          <EyeSlash class="size-4" />
          {env.slide()?.hidden ? 'Unhide slide' : 'Hide slide'}
        </RibbonTextButton>
      </RibbonGroup>
    </>
  );
}

export function ViewTab() {
  const env = useRibbon();
  const view = () => env.view.options();
  const percent = () => {
    const z = env.zoom();
    return z === 'fit' ? undefined : Math.round(z * 100);
  };
  return (
    <>
      <RibbonGroup label="Presentation Views" icon={<Rectangle />}>
        <RibbonTextButton
          large
          aria-label="Normal"
          aria-pressed={!env.sorter()}
          variant={env.sorter() ? 'ghost' : 'primary'}
          onClick={() => env.setSorter(false)}
        >
          <Rectangle class="size-4" />
          Normal
        </RibbonTextButton>
        <RibbonTextButton
          large
          aria-label="Slide Sorter"
          aria-pressed={env.sorter()}
          variant={env.sorter() ? 'primary' : 'ghost'}
          data-testid="pptx-tab-view-sorter"
          onClick={() => env.setSorter(true)}
        >
          <SquaresFour class="size-4" />
          Slide Sorter
        </RibbonTextButton>
      </RibbonGroup>
      <Show when={env.openSlideMaster}>
        {(open) => (
          <RibbonGroup label="Master Views" icon={<Layout />}>
            <RibbonTextButton
              large
              aria-label="Slide Master"
              tooltip="Slide Master: edit the slide masters and layouts"
              data-testid="pptx-view-slide-master"
              onClick={() => open()()}
            >
              <Layout class="size-4" />
              Slide Master
            </RibbonTextButton>
          </RibbonGroup>
        )}
      </Show>
      <RibbonGroup label="Zoom" icon={<MagnifyingGlassPlus />}>
        <RibbonStack>
          <RibbonRow>
            <RibbonButton
              aria-label="Zoom out"
              tooltip="Zoom out (⌘−)"
              onClick={() =>
                env.setZoom(Math.max(0.1, (percent() ?? 100) / 100 / 1.25))
              }
            >
              <MagnifyingGlassMinus />
            </RibbonButton>
            <NumberField
              label="Zoom"
              unit="%"
              value={percent()}
              min={10}
              max={400}
              step={10}
              precision={0}
              onCommit={(v) => env.setZoom(v / 100)}
            />
            <RibbonButton
              aria-label="Zoom in"
              tooltip="Zoom in (⌘+)"
              onClick={() =>
                env.setZoom(Math.min(4, ((percent() ?? 100) / 100) * 1.25))
              }
            >
              <MagnifyingGlassPlus />
            </RibbonButton>
          </RibbonRow>
        </RibbonStack>
        <RibbonTextButton
          large
          aria-label="Fit to window"
          variant={env.zoom() === 'fit' ? 'primary' : 'ghost'}
          onClick={() => env.setZoom('fit')}
        >
          <ArrowsOut class="size-4" />
          Fit
        </RibbonTextButton>
      </RibbonGroup>
      <RibbonGroup label="Show" icon={<Ruler />}>
        <RibbonStack>
          <RibbonTextButton
            aria-label="Ruler"
            aria-pressed={view().ruler}
            variant={view().ruler ? 'primary' : 'ghost'}
            data-testid="pptx-view-ruler"
            onClick={() => env.view.set({ ruler: !view().ruler })}
          >
            <Ruler class="size-4" />
            Ruler
          </RibbonTextButton>
          <RibbonTextButton
            aria-label="Gridlines"
            aria-pressed={view().gridlines}
            variant={view().gridlines ? 'primary' : 'ghost'}
            data-testid="pptx-view-gridlines"
            onClick={() => env.view.set({ gridlines: !view().gridlines })}
          >
            <GridFour class="size-4" />
            Gridlines
          </RibbonTextButton>
          <RibbonTextButton
            aria-label="Guides"
            tooltip="Guides (⌥F9)"
            aria-pressed={view().drawingGuides}
            variant={view().drawingGuides ? 'primary' : 'ghost'}
            data-testid="pptx-view-guides"
            onClick={() =>
              env.view.set({ drawingGuides: !view().drawingGuides })
            }
          >
            <GuidesIcon class="size-4" />
            Guides
          </RibbonTextButton>
        </RibbonStack>
        <RibbonStack>
          <RibbonPopover
            label="Grid settings"
            text="Grid Settings"
            icon={<GearSix class="size-4" />}
            testId="pptx-view-grid-settings"
          >
            {() => (
              <div class="flex min-w-60 flex-col text-ink text-xs">
                <PopoverLabel>Snap to</PopoverLabel>
                <PopoverItem
                  label="Snap objects to grid"
                  checkbox
                  active={view().snapToGrid}
                  testId="pptx-view-snap-grid"
                  onClick={() =>
                    env.view.set({ snapToGrid: !view().snapToGrid })
                  }
                />
                <PopoverSeparator />
                <PopoverLabel>Grid settings</PopoverLabel>
                <label class="flex items-center justify-between gap-2 px-2 py-1">
                  Spacing
                  <select
                    class="h-7 rounded-md border border-edge-muted bg-input px-1 text-ink text-xs"
                    data-testid="pptx-view-grid-spacing"
                    value={String(view().gridSpacing)}
                    onChange={(e) =>
                      env.view.set({
                        gridSpacing: Number(e.currentTarget.value),
                      })
                    }
                  >
                    <For each={GRID_SPACINGS}>
                      {(s) => (
                        <option value={String(s.value)}>{s.label}</option>
                      )}
                    </For>
                  </select>
                </label>
                <PopoverItem
                  label="Display grid on screen"
                  checkbox
                  active={view().gridlines}
                  onClick={() => env.view.set({ gridlines: !view().gridlines })}
                />
                <PopoverSeparator />
                <PopoverLabel>Guide settings</PopoverLabel>
                <PopoverItem
                  label="Display drawing guides on screen"
                  checkbox
                  active={view().drawingGuides}
                  testId="pptx-view-drawing-guides"
                  onClick={() =>
                    env.view.set({ drawingGuides: !view().drawingGuides })
                  }
                />
                <PopoverItem
                  label="Display smart guides when shapes are aligned"
                  checkbox
                  active={view().guides}
                  testId="pptx-view-smart-guides"
                  onClick={() => env.view.set({ guides: !view().guides })}
                />
              </div>
            )}
          </RibbonPopover>
          <RibbonTextButton
            aria-label="Notes"
            aria-pressed={env.notesVisible()}
            variant={env.notesVisible() ? 'primary' : 'ghost'}
            onClick={env.toggleNotes}
          >
            <Notepad class="size-4" />
            Notes
          </RibbonTextButton>
        </RibbonStack>
      </RibbonGroup>
    </>
  );
}

/** Size of the selection: one shape's, or the bounds of several. */
function selectionSize(env: ReturnType<typeof useRibbon>) {
  const shapes = env.selection();
  if (shapes.length === 1) return { w: shapes[0].w, h: shapes[0].h };
  const b = unionBounds(shapes.map(boxOf));
  return b ? { w: b.w, h: b.h } : undefined;
}

export function ShapeFormatTab() {
  const env = useRibbon();
  const c = env.commands;
  const ro = () => env.readonly();
  const one = () =>
    env.selection().length === 1 ? env.selection()[0] : undefined;
  const fillCss = () =>
    swatchCss(one()?.fill?.replace('#', ''), env.deck()?.themeColors ?? []);
  return (
    <>
      <RibbonGroup label="Insert Shapes" icon={<ShapesIcon />}>
        <RibbonPopover
          large
          label="Insert shape"
          text="Shapes"
          icon={<ShapesIcon />}
          disabled={ro()}
        >
          {(close) => (
            <ShapeGallery
              load={env.presetPaths}
              onPick={(preset) => {
                close();
                fireAndForget(c.insertShape(preset), 'pptx-editor');
              }}
            />
          )}
        </RibbonPopover>
        <RibbonStack>
          <EditShapeMenu />
          <MergeShapesMenu />
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup
        label="Shape Styles"
        icon={<PaintBucket />}
        launcher={() => env.openFormatPane('shape')}
      >
        <ShapeStyles />
        <RibbonStack>
          <RibbonPopover
            label="Shape fill"
            text="Shape Fill"
            icon={
              <span class="flex flex-col items-center">
                <PaintBucket class="size-3.5" />
                <span
                  class="-mt-0.5 h-[3px] w-3.5 rounded-sm"
                  style={{ background: fillCss() ?? 'transparent' }}
                />
              </span>
            }
            disabled={ro()}
          >
            {(close) => <FillMenu close={close} />}
          </RibbonPopover>
          <RibbonPopover
            label="Shape outline"
            text="Shape Outline"
            icon={<PenNib />}
            disabled={ro()}
          >
            {(close) => <OutlineMenu close={close} />}
          </RibbonPopover>
          <ShapeEffectsMenu
            label="Shape effects"
            text="Shape Effects"
            testId="pptx-shape-effects"
          />
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup
        label="WordArt Styles"
        launcher={() => env.openFormatPane('text')}
      >
        <TextEffectsMenu />
      </RibbonGroup>
      <RibbonGroup label="Arrange" icon={<Stack />}>
        <RibbonStack>
          <RibbonTextButton
            aria-label="Bring forward"
            tooltip="Bring forward (⌘])"
            disabled={ro()}
            onClick={() => c.arrange('forward')}
          >
            <ArrowUp />
            Bring Forward
          </RibbonTextButton>
          <RibbonTextButton
            aria-label="Send backward"
            tooltip="Send backward (⌘[)"
            disabled={ro()}
            onClick={() => c.arrange('backward')}
          >
            <ArrowDown />
            Send Backward
          </RibbonTextButton>
          <RibbonPopover
            label="Arrange"
            text="Arrange"
            icon={<Stack />}
            disabled={ro()}
          >
            {(close) => <ArrangeMenu close={close} />}
          </RibbonPopover>
        </RibbonStack>
      </RibbonGroup>
      <RibbonGroup label="Size" launcher={() => env.openFormatPane('size')}>
        <SizeFields
          height={selectionSize(env)?.h}
          width={selectionSize(env)?.w}
          disabled={ro()}
          heightLabel="Shape height"
          widthLabel="Shape width"
          heightTestId="pptx-shape-height"
          widthTestId="pptx-shape-width"
          onHeight={(h) => c.resize({ h })}
          onWidth={(w) => c.resize({ w })}
        />
      </RibbonGroup>
    </>
  );
}

/**
 * Theme quick styles, as in PowerPoint's Shape Styles gallery: a filled
 * row per accent and an outlined row.
 */
function ShapeStyles() {
  const env = useRibbon();
  const c = env.commands;
  const accents = () =>
    (env.deck()?.themeColors ?? []).filter(([slot]) =>
      /^(dk1|accent\d)$/.test(slot)
    );
  const value = (slot: string) => (slot === 'dk1' ? 'tx1' : slot);
  return (
    <RibbonPopover
      large
      label="Shape styles"
      text="Styles"
      icon={<span class="size-3 rounded-sm bg-accent" />}
      disabled={env.readonly()}
    >
      {(close) => (
        <div class="flex flex-col gap-1.5">
          <div class="px-1 text-ink-muted text-xs">Theme styles</div>
          <For each={['solid', 'outline', 'light'] as const}>
            {(kind) => (
              <div class="flex gap-1 px-1">
                <For each={accents()}>
                  {([slot, css]) => (
                    <button
                      type="button"
                      title={`${kind} ${slot}`}
                      class="flex h-6 w-9 items-center justify-center rounded-sm border-2 font-semibold text-[9px]"
                      style={{
                        background:
                          kind === 'solid'
                            ? css
                            : kind === 'light'
                              ? `color-mix(in srgb, ${css} 20%, white)`
                              : 'white',
                        'border-color': css,
                        color: kind === 'solid' ? 'white' : css,
                      }}
                      onClick={() => {
                        close();
                        const v = value(slot);
                        fireAndForget(c.styleShapes(kind, v), 'pptx-editor');
                      }}
                    >
                      Abc
                    </button>
                  )}
                </For>
              </div>
            )}
          </For>
        </div>
      )}
    </RibbonPopover>
  );
}

const TRANSITIONS: { kind: TransitionKind; label: string }[] = [
  { kind: 'none', label: 'None' },
  { kind: 'morph', label: 'Morph' },
  { kind: 'fade', label: 'Fade' },
  { kind: 'push', label: 'Push' },
  { kind: 'wipe', label: 'Wipe' },
  { kind: 'split', label: 'Split' },
  { kind: 'reveal', label: 'Reveal' },
  { kind: 'cut', label: 'Cut' },
  { kind: 'randomBar', label: 'Random bars' },
  { kind: 'shape', label: 'Shape' },
  { kind: 'uncover', label: 'Uncover' },
  { kind: 'cover', label: 'Cover' },
  { kind: 'zoom', label: 'Zoom' },
  { kind: 'flash', label: 'Flash' },
  { kind: 'dissolve', label: 'Dissolve' },
];

/** Effect options per transition, as PowerPoint names them. */
const EFFECT_OPTIONS: Partial<Record<TransitionKind, [string, string][]>> = {
  fade: [
    ['smooth', 'Smoothly'],
    ['black', 'Through black'],
  ],
  push: [
    ['u', 'From bottom'],
    ['l', 'From right'],
    ['d', 'From top'],
    ['r', 'From left'],
  ],
  wipe: [
    ['l', 'From right'],
    ['u', 'From bottom'],
    ['r', 'From left'],
    ['d', 'From top'],
  ],
  cover: [
    ['l', 'From right'],
    ['u', 'From bottom'],
    ['r', 'From left'],
    ['d', 'From top'],
    ['lu', 'From bottom-right'],
    ['ru', 'From bottom-left'],
    ['ld', 'From top-right'],
    ['rd', 'From top-left'],
  ],
  uncover: [
    ['l', 'To left'],
    ['u', 'To top'],
    ['r', 'To right'],
    ['d', 'To bottom'],
  ],
  split: [
    ['vertOut', 'Vertical out'],
    ['vertIn', 'Vertical in'],
    ['horzOut', 'Horizontal out'],
    ['horzIn', 'Horizontal in'],
  ],
  reveal: [
    ['l', 'From right'],
    ['r', 'From left'],
  ],
  randomBar: [
    ['vert', 'Vertical'],
    ['horz', 'Horizontal'],
  ],
  shape: [
    ['circle', 'Circle'],
    ['diamond', 'Diamond'],
    ['plus', 'Plus'],
  ],
  zoom: [
    ['in', 'In'],
    ['out', 'Out'],
  ],
  morph: [
    ['byObject', 'Objects'],
    ['byWord', 'Words'],
    ['byChar', 'Characters'],
  ],
};

/** A thumbnail of how a transition moves. */
function TransitionIcon(props: { kind: TransitionKind }) {
  const k = () => props.kind;
  return (
    <svg viewBox="0 0 24 16" class="h-4 w-6">
      <rect
        x="0.5"
        y="0.5"
        width="23"
        height="15"
        rx="1.5"
        class="fill-none stroke-current/40"
      />
      <Show when={k() === 'fade' || k() === 'dissolve' || k() === 'flash'}>
        <rect
          x="3"
          y="3"
          width="18"
          height="10"
          rx="1"
          class="fill-current/30"
        />
      </Show>
      <Show
        when={
          k() === 'push' ||
          k() === 'cover' ||
          k() === 'uncover' ||
          k() === 'reveal'
        }
      >
        <rect
          x="9"
          y="3"
          width="12"
          height="10"
          rx="1"
          class="fill-current/40"
        />
        <path
          d="M4 8h4M6 6l2 2-2 2"
          class="fill-none stroke-current"
          stroke-width="1.2"
        />
      </Show>
      <Show when={k() === 'wipe' || k() === 'randomBar'}>
        <rect x="3" y="3" width="9" height="10" class="fill-current/40" />
        <path d="M12 3v10" class="stroke-current" stroke-width="1.2" />
      </Show>
      <Show when={k() === 'split'}>
        <path
          d="M12 3v10M8 8H4M16 8h4"
          class="fill-none stroke-current"
          stroke-width="1.2"
        />
      </Show>
      <Show when={k() === 'shape' || k() === 'zoom'}>
        <circle
          cx="12"
          cy="8"
          r="4"
          class="fill-current/40 stroke-current"
          stroke-width="1"
        />
      </Show>
      <Show when={k() === 'morph'}>
        <path
          d="M5 11 Q12 1 19 11"
          class="fill-none stroke-current"
          stroke-width="1.2"
        />
      </Show>
      <Show when={k() === 'cut'}>
        <path d="M12 2v12" class="stroke-current" stroke-width="1.5" />
      </Show>
    </svg>
  );
}

export function TransitionsTab() {
  const env = useRibbon();
  const c = env.commands;
  const ro = () => env.readonly();
  const current = () => env.slide()?.transition;
  const kind = () => (current()?.kind ?? 'none') as TransitionKind;
  const options = () => EFFECT_OPTIONS[kind()];
  return (
    <>
      <RibbonGroup label="Transition to this slide">
        <div class="flex items-center gap-0.5" data-testid="pptx-transitions">
          <For each={TRANSITIONS}>
            {(t) => (
              <button
                type="button"
                title={t.label}
                aria-pressed={kind() === t.kind}
                data-testid={`pptx-transition-${t.kind}`}
                disabled={ro()}
                class="flex h-14 w-14 flex-col items-center justify-center gap-1 rounded-md text-[10px] leading-tight hover:bg-ink/5 disabled:opacity-50"
                classList={{ 'bg-accent-bg text-accent': kind() === t.kind }}
                onClick={() =>
                  fireAndForget(
                    c.setTransition({ kind: t.kind }),
                    'pptx-editor'
                  )
                }
              >
                <TransitionIcon kind={t.kind} />
                {t.label}
              </button>
            )}
          </For>
        </div>
        <Show when={options()}>
          {(list) => (
            <RibbonPopover
              large
              label="Effect options"
              text="Effect options"
              icon={<span class="sr-only">Effect options</span>}
              disabled={ro()}
            >
              {(close) => (
                <div class="flex min-w-44 flex-col">
                  <For each={list()}>
                    {([direction, label]) => (
                      <PopoverItem
                        label={label}
                        active={current()?.direction === direction}
                        onClick={() => {
                          close();
                          fireAndForget(
                            c.setTransition({ kind: kind(), direction }),
                            'pptx-editor'
                          );
                        }}
                      />
                    )}
                  </For>
                </div>
              )}
            </RibbonPopover>
          )}
        </Show>
      </RibbonGroup>
      <RibbonGroup label="Timing">
        <RibbonStack>
          <div class="flex items-center gap-1 text-ink-muted text-xs">
            <span class="w-14 px-1" aria-hidden="true">
              Duration
            </span>
            <NumberField
              label="Duration (seconds)"
              unit="s"
              value={(current()?.durationMs ?? 0) / 1000 || undefined}
              min={0.01}
              max={59.99}
              step={0.25}
              precision={2}
              disabled={ro() || kind() === 'none'}
              testId="pptx-transition-duration"
              onCommit={(s) =>
                fireAndForget(
                  c.setTransition({
                    kind: kind(),
                    durationMs: Math.round(s * 1000),
                  }),
                  'pptx-editor'
                )
              }
            />
          </div>
          <RibbonTextButton
            aria-label="Apply to all"
            disabled={ro()}
            data-testid="pptx-transition-all"
            onClick={() =>
              fireAndForget(
                c.setTransition({ kind: kind(), applyToAll: true }),
                'pptx-editor'
              )
            }
          >
            <Stack />
            Apply To All
          </RibbonTextButton>
        </RibbonStack>
        <RibbonStack>
          <span class="px-1 text-ink-muted text-xs">Advance Slide</span>
          <label class="flex items-center gap-1 px-1 text-xs">
            <input
              type="checkbox"
              class="accent-accent"
              disabled={ro()}
              checked={current()?.advanceOnClick ?? true}
              onChange={(e) =>
                fireAndForget(
                  c.setTransition({
                    kind: kind(),
                    advanceOnClick: e.currentTarget.checked,
                  }),
                  'pptx-editor'
                )
              }
            />
            On Mouse Click
          </label>
          <div class="flex items-center gap-1">
            <label class="flex items-center gap-1 px-1 text-xs">
              <input
                type="checkbox"
                class="accent-accent"
                disabled={ro()}
                checked={current()?.advanceAfterMs !== undefined}
                onChange={(e) =>
                  fireAndForget(
                    c.setTransition({
                      kind: kind(),
                      advanceAfterMs: e.currentTarget.checked ? 5000 : 0,
                    }),
                    'pptx-editor'
                  )
                }
              />
              After
            </label>
            <NumberField
              label="Advance after (seconds)"
              unit="s"
              value={
                current()?.advanceAfterMs !== undefined
                  ? current()!.advanceAfterMs! / 1000
                  : undefined
              }
              min={0}
              max={3600}
              precision={2}
              disabled={ro() || current()?.advanceAfterMs === undefined}
              onCommit={(s) =>
                fireAndForget(
                  c.setTransition({
                    kind: kind(),
                    advanceAfterMs: Math.round(s * 1000),
                  }),
                  'pptx-editor'
                )
              }
            />
          </div>
        </RibbonStack>
      </RibbonGroup>
    </>
  );
}
