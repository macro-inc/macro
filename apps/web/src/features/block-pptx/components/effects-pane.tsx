/**
 * The format pane's Effects section (shadow, reflection, glow, and soft
 * edges, each with its preset gallery and numeric options) and, for
 * pictures, its Picture section (corrections, recolor, transparency, and
 * crop), both reading the selection's current values from the outline.
 */

import { PaneGroup } from '@core/component/OfficeSidePane/group';
import type {
  EffectsOutline,
  PictureRecolor,
  ShapeOutline,
} from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDown from '@icon/system/regular/caret-down.svg';
import { Popover } from '@kobalte/core/popover';
import { Button } from '@ui/components/Button';
import { createMemo, createSignal, For, type JSX, Show } from 'solid-js';
import { shadowPreset } from '../core/effects';
import { swatchCss } from '../core/palette';
import { NO_CROP, RECOLOR_ROWS, recolorLabel } from '../core/picture';
import type { EffectsChange } from '../primitives/create-editor-commands';
import {
  PaneColor,
  PaneNumber,
  PaneRow,
  PaneSelect,
  PaneSlider,
} from './pane-controls';
import {
  type GalleryColors,
  GlowGallery,
  galleryColors,
  ReflectionGallery,
  ShadowGallery,
  SoftEdgeGallery,
} from './ribbon/effects-menu';
import type { RibbonEnv } from './ribbon/ribbon';

/** A "Presets" button opening an effect's gallery. */
function PresetsButton(props: {
  label: string;
  testId: string;
  disabled?: boolean;
  children: (close: () => void) => JSX.Element;
}) {
  const [open, setOpen] = createSignal(false);
  return (
    <Popover
      open={open()}
      onOpenChange={setOpen}
      placement="bottom-end"
      gutter={4}
    >
      <Popover.Trigger
        class="flex h-7 w-full min-w-0 items-center justify-between gap-1 rounded-md border border-edge-muted bg-input px-2 text-ink text-xs disabled:opacity-50"
        disabled={props.disabled}
        data-testid={props.testId}
      >
        <span class="truncate">{props.label}</span>
        <CaretDown class="size-3 shrink-0 text-ink-extra-muted" />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content class="menu-surface z-action-menu p-2 text-xs outline-none">
          {props.children(() => setOpen(false))}
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

const pct = (v: number | undefined) =>
  v === undefined ? undefined : Math.round(v * 1000) / 10;

/** What each effect group of the pane reads and writes. */
interface EffectGroupProps {
  effects: EffectsOutline | undefined;
  colors: GalleryColors;
  readonly: boolean;
  set: (change: EffectsChange, group?: string) => unknown;
}

function ShadowGroup(props: EffectGroupProps) {
  const shadow = () => props.effects?.shadow;
  const presetLabel = () => {
    const s = shadow();
    if (!s) return 'No Shadow';
    return (s.preset && shadowPreset(s.preset)?.label) || 'Custom';
  };
  return (
    <PaneGroup
      title="Shadow"
      testId="pptx-pane-shadow"
      open={!!shadow()}
      toggle={{
        checked: !!shadow(),
        disabled: props.readonly,
        onChange: (on) =>
          props.set({ shadow: on ? 'outerBottomRight' : 'none' }),
      }}
    >
      <PaneRow label="Presets">
        <PresetsButton
          label={presetLabel()}
          testId="pptx-pane-shadow-presets"
          disabled={props.readonly}
        >
          {(close) => (
            <ShadowGallery
              current={shadow()}
              testPrefix="pptx-pane-shadow-preset"
              onPick={(spec) => {
                close();
                void props.set({ shadow: spec });
              }}
            />
          )}
        </PresetsButton>
      </PaneRow>
      <PaneColor
        label="Color"
        value={shadow()?.color}
        colors={props.colors}
        disabled={props.readonly}
        testId="pptx-pane-shadow-color"
        onPick={(color) => {
          props.set({ shadow: { color } });
        }}
      />
      <PaneSlider
        label="Transparency"
        unit="%"
        min={0}
        max={100}
        value={pct(shadow()?.transparency)}
        disabled={props.readonly}
        testId="pptx-pane-shadow-transparency"
        onApply={(v, g) => props.set({ shadow: { transparency: v / 100 } }, g)}
      />
      <PaneSlider
        label="Size"
        unit="%"
        min={1}
        max={200}
        value={shadow()?.sizePct}
        disabled={props.readonly || shadow()?.kind === 'inner'}
        testId="pptx-pane-shadow-size"
        onApply={(v, g) => props.set({ shadow: { sizePct: v } }, g)}
      />
      <PaneSlider
        label="Blur"
        unit="pt"
        min={0}
        max={100}
        value={shadow()?.blurPt}
        disabled={props.readonly}
        testId="pptx-pane-shadow-blur"
        onApply={(v, g) => props.set({ shadow: { blurPt: v } }, g)}
      />
      <PaneSlider
        label="Angle"
        unit="°"
        min={0}
        max={359}
        value={shadow()?.angleDeg}
        disabled={props.readonly}
        testId="pptx-pane-shadow-angle"
        onApply={(v, g) => props.set({ shadow: { angleDeg: v } }, g)}
      />
      <PaneSlider
        label="Distance"
        unit="pt"
        min={0}
        max={200}
        value={shadow()?.distancePt}
        disabled={props.readonly}
        testId="pptx-pane-shadow-distance"
        onApply={(v, g) => props.set({ shadow: { distancePt: v } }, g)}
      />
    </PaneGroup>
  );
}

function ReflectionGroup(props: EffectGroupProps) {
  const reflection = () => props.effects?.reflection;
  const accent = () =>
    swatchCss('accent1', props.colors.themeColors) ?? '#4472C4';
  return (
    <PaneGroup
      title="Reflection"
      testId="pptx-pane-reflection"
      open={!!reflection()}
      toggle={{
        checked: !!reflection(),
        disabled: props.readonly,
        onChange: (on) =>
          props.set({ reflection: on ? 'tightTouching' : 'none' }),
      }}
    >
      <PaneRow label="Presets">
        <PresetsButton
          label={reflection() ? 'Reflection' : 'No Reflection'}
          testId="pptx-pane-reflection-presets"
          disabled={props.readonly}
        >
          {(close) => (
            <ReflectionGallery
              current={reflection()}
              accent={accent()}
              testPrefix="pptx-pane-reflection-preset"
              onPick={(spec) => {
                close();
                void props.set({ reflection: spec });
              }}
            />
          )}
        </PresetsButton>
      </PaneRow>
      <PaneSlider
        label="Transparency"
        unit="%"
        min={0}
        max={100}
        value={pct(reflection()?.transparency)}
        disabled={props.readonly}
        testId="pptx-pane-reflection-transparency"
        onApply={(v, g) =>
          props.set({ reflection: { transparency: v / 100 } }, g)
        }
      />
      <PaneSlider
        label="Size"
        unit="%"
        min={1}
        max={100}
        value={reflection()?.sizePct}
        disabled={props.readonly}
        testId="pptx-pane-reflection-size"
        onApply={(v, g) => props.set({ reflection: { sizePct: v } }, g)}
      />
      <PaneSlider
        label="Distance"
        unit="pt"
        min={0}
        max={100}
        value={reflection()?.distancePt}
        disabled={props.readonly}
        testId="pptx-pane-reflection-distance"
        onApply={(v, g) => props.set({ reflection: { distancePt: v } }, g)}
      />
      <PaneSlider
        label="Blur"
        unit="pt"
        min={0}
        max={100}
        value={reflection()?.blurPt}
        disabled={props.readonly}
        testId="pptx-pane-reflection-blur"
        onApply={(v, g) => props.set({ reflection: { blurPt: v } }, g)}
      />
    </PaneGroup>
  );
}

function GlowGroup(props: EffectGroupProps) {
  const glow = () => props.effects?.glow;
  return (
    <PaneGroup
      title="Glow"
      testId="pptx-pane-glow"
      open={!!glow()}
      toggle={{
        checked: !!glow(),
        disabled: props.readonly,
        onChange: (on) =>
          props.set({ glow: on ? { sizePt: 5, color: 'accent1' } : 'none' }),
      }}
    >
      <PaneRow label="Presets">
        <PresetsButton
          label={glow() ? `${glow()?.sizePt} pt glow` : 'No Glow'}
          testId="pptx-pane-glow-presets"
          disabled={props.readonly}
        >
          {(close) => (
            <GlowGallery
              current={glow()}
              colors={props.colors}
              testPrefix="pptx-pane-glow-preset"
              onPick={(spec) => {
                close();
                void props.set({ glow: spec });
              }}
            />
          )}
        </PresetsButton>
      </PaneRow>
      <PaneColor
        label="Color"
        value={glow()?.color}
        colors={props.colors}
        disabled={props.readonly}
        testId="pptx-pane-glow-color"
        onPick={(color) => {
          props.set({ glow: { color } });
        }}
      />
      <PaneSlider
        label="Size"
        unit="pt"
        min={0}
        max={150}
        value={glow()?.sizePt}
        disabled={props.readonly}
        testId="pptx-pane-glow-size"
        onApply={(v, g) => props.set({ glow: { sizePt: v } }, g)}
      />
      <PaneSlider
        label="Transparency"
        unit="%"
        min={0}
        max={100}
        value={pct(glow()?.transparency)}
        disabled={props.readonly}
        testId="pptx-pane-glow-transparency"
        onApply={(v, g) => props.set({ glow: { transparency: v / 100 } }, g)}
      />
    </PaneGroup>
  );
}

function SoftEdgeGroup(props: EffectGroupProps) {
  const softEdge = () => props.effects?.softEdge;
  const accent = () =>
    swatchCss('accent1', props.colors.themeColors) ?? '#4472C4';
  return (
    <PaneGroup
      title="Soft edges"
      testId="pptx-pane-soft-edges"
      open={!!softEdge()}
      toggle={{
        checked: !!softEdge(),
        disabled: props.readonly,
        onChange: (on) => props.set({ softEdge: on ? { sizePt: 5 } : 'none' }),
      }}
    >
      <PaneRow label="Presets">
        <PresetsButton
          label={softEdge() ? `${softEdge()?.sizePt} Point` : 'No Soft Edges'}
          testId="pptx-pane-soft-edge-presets"
          disabled={props.readonly}
        >
          {(close) => (
            <SoftEdgeGallery
              current={softEdge()}
              accent={accent()}
              testPrefix="pptx-pane-soft-edge-preset"
              onPick={(size) => {
                close();
                void props.set({
                  softEdge: size === 'none' ? 'none' : { sizePt: size },
                });
              }}
            />
          )}
        </PresetsButton>
      </PaneRow>
      <PaneSlider
        label="Size"
        unit="pt"
        min={0}
        max={100}
        value={softEdge()?.sizePt ?? 0}
        disabled={props.readonly}
        testId="pptx-pane-soft-edge-size"
        onApply={(v, g) =>
          props.set({ softEdge: v > 0 ? { sizePt: v } : 'none' }, g)
        }
      />
    </PaneGroup>
  );
}

/** Shadow, Reflection, Glow, and Soft Edges for the selected shapes. */
export function EffectsPaneSections(props: { env: RibbonEnv }) {
  const env = props.env;
  const effects = () => env.selection()[0]?.effects;
  const colors = () => galleryColors(env);
  const set = (change: EffectsChange, group?: string) =>
    env.commands.setShapeEffects(change, group);
  return (
    <div data-testid="pptx-pane-effects">
      <ShadowGroup
        effects={effects()}
        colors={colors()}
        readonly={env.readonly()}
        set={set}
      />
      <ReflectionGroup
        effects={effects()}
        colors={colors()}
        readonly={env.readonly()}
        set={set}
      />
      <GlowGroup
        effects={effects()}
        colors={colors()}
        readonly={env.readonly()}
        set={set}
      />
      <SoftEdgeGroup
        effects={effects()}
        colors={colors()}
        readonly={env.readonly()}
        set={set}
      />
    </div>
  );
}

/** Corrections, recolor, transparency, and crop of the selected pictures. */
export function PicturePaneSections(props: { env: RibbonEnv }) {
  const env = props.env;
  const c = env.commands;
  const ro = () => env.readonly();
  const picture = (): ShapeOutline | undefined =>
    env.selection().find((s) => s.kind === 'picture');
  const info = () => picture()?.picture;
  const crop = () => info()?.crop ?? NO_CROP;
  const recolors = RECOLOR_ROWS.flatMap((row) => row.presets);
  // A new array makes the Select re-assert its value; rebuild only when the
  // picture's recolor changes.
  const recolor = createMemo(() => info()?.recolor ?? 'none');
  const recolorOptions = createMemo(() =>
    recolors.some((r) => r.value === recolor())
      ? recolors
      : [{ value: recolor(), label: recolorLabel(recolor()) }, ...recolors]
  );
  return (
    <div data-testid="pptx-pane-picture">
      <Show
        when={picture()}
        fallback={
          <p class="p-3 text-ink-muted text-xs">
            Select a picture to adjust it.
          </p>
        }
      >
        <PaneGroup title="Picture Corrections" testId="pptx-pane-corrections">
          <PaneSlider
            label="Brightness"
            unit="%"
            min={-100}
            max={100}
            value={pct(info()?.brightness)}
            disabled={ro()}
            testId="pptx-pane-brightness"
            onApply={(v, g) => c.formatPicture({ brightness: v / 100 }, g)}
          />
          <PaneSlider
            label="Contrast"
            unit="%"
            min={-100}
            max={100}
            value={pct(info()?.contrast)}
            disabled={ro()}
            testId="pptx-pane-contrast"
            onApply={(v, g) => c.formatPicture({ contrast: v / 100 }, g)}
          />
          <div class="flex justify-end">
            <Button
              size="sm"
              variant="secondary"
              disabled={ro()}
              data-testid="pptx-pane-corrections-reset"
              onClick={() =>
                fireAndForget(
                  c.formatPicture({ brightness: 0, contrast: 0 }),
                  'pptx-editor'
                )
              }
            >
              Reset
            </Button>
          </div>
        </PaneGroup>
        <PaneGroup title="Picture Color" testId="pptx-pane-color">
          <PaneSelect<PictureRecolor>
            label="Recolor"
            value={info()?.recolor ?? 'none'}
            options={recolorOptions()}
            disabled={ro()}
            testId="pptx-pane-recolor"
            onChange={(recolor) =>
              fireAndForget(c.formatPicture({ recolor }), 'pptx-editor')
            }
          />
        </PaneGroup>
        <PaneGroup
          title="Picture Transparency"
          testId="pptx-pane-transparency-group"
        >
          <PaneSlider
            label="Transparency"
            unit="%"
            min={0}
            max={100}
            value={pct(info()?.transparency)}
            disabled={ro()}
            testId="pptx-pane-transparency"
            onApply={(v, g) => c.formatPicture({ transparency: v / 100 }, g)}
          />
        </PaneGroup>
        <PaneGroup title="Crop" testId="pptx-pane-crop">
          <p class="text-ink-muted text-xs">
            Percent of the picture cut off each side (negative adds space).
          </p>
          <For
            each={
              [
                ['Left', 'left'],
                ['Top', 'top'],
                ['Right', 'right'],
                ['Bottom', 'bottom'],
              ] as const
            }
          >
            {([label, edge]) => (
              <PaneNumber
                label={label}
                unit="%"
                value={pct(crop()[edge])}
                min={-500}
                max={99}
                precision={1}
                disabled={ro()}
                testId={`pptx-pane-crop-${edge}`}
                onCommit={(v) =>
                  fireAndForget(
                    c.cropPictures(() => ({ [edge]: v / 100 })),
                    'pptx-editor'
                  )
                }
              />
            )}
          </For>
          <div class="flex justify-end gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              disabled={ro()}
              onClick={() =>
                fireAndForget(c.fitPictures('fill'), 'pptx-editor')
              }
            >
              Fill
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={ro()}
              onClick={() => fireAndForget(c.fitPictures('fit'), 'pptx-editor')}
            >
              Fit
            </Button>
          </div>
        </PaneGroup>
        <div class="flex justify-end p-3">
          <Button
            size="sm"
            variant="secondary"
            disabled={ro()}
            data-testid="pptx-pane-picture-reset"
            onClick={() => fireAndForget(c.resetPictures(true), 'pptx-editor')}
          >
            Reset Picture & Size
          </Button>
        </div>
      </Show>
    </div>
  );
}
