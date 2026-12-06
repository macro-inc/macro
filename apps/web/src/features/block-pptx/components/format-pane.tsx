/**
 * The format pane, docked right of the slide as in PowerPoint: fill and
 * line, effects, size and position, picture, and text box and paragraph
 * settings, and the slide background. Every control shows the effective
 * value, inherited from the layout, master or theme or not, as PowerPoint
 * does.
 */

import type {
  BodyOutline,
  FillKind,
  ParagraphStyle,
  ShapeOutline,
  TextDirection,
} from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import FrameCorners from '@icon/system/regular/frame-corners.svg';
import ImageIcon from '@icon/system/regular/image.svg';
import PaintBucket from '@icon/system/regular/paint-bucket.svg';
import Sparkle from '@icon/system/regular/sparkle.svg';
import TextAa from '@icon/system/regular/text-aa.svg';
import { Button, Tabs } from '@ui';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { type FillPatch, mergeFill, transparencyOf } from '../core/fill';
import { boxOf } from '../core/geometry';
import { unionBounds } from '../core/selection';
import { directionChoices } from '../core/text-direction';
import { EffectsPaneSections, PicturePaneSections } from './effects-pane';
import {
  ARROW_OPTIONS,
  ArrowPreview,
  DASH_OPTIONS,
  DashPreview,
} from './line-previews';
import {
  PaneCheckbox,
  PaneChoice,
  PaneColor,
  type PaneColors,
  PaneGroup,
  PaneNumber,
  PaneSelect,
  PaneShell,
  PaneSlider,
} from './pane-controls';
import type { RibbonEnv } from './ribbon/ribbon';

export type PaneSection =
  | 'shape'
  | 'effects'
  | 'size'
  | 'picture'
  | 'text'
  | 'background';

type FillChoice = 'none' | 'solid' | 'gradient';

type ParagraphAlign = ParagraphStyle['align'];

const ALIGN_OPTIONS: { value: ParagraphAlign; label: string }[] = [
  { value: 'left', label: 'Left' },
  { value: 'center', label: 'Centered' },
  { value: 'right', label: 'Right' },
  { value: 'justify', label: 'Justified' },
  { value: 'distributed', label: 'Distributed' },
];

/** The value every selected shape shares, else `undefined`. */
function shared<T>(shapes: ShapeOutline[], read: (s: ShapeOutline) => T) {
  const first = shapes[0];
  if (!first) return undefined;
  const value = read(first);
  return shapes.every((s) => read(s) === value) ? value : undefined;
}

function fillChoice(kind: FillKind | undefined): FillChoice | undefined {
  if (kind === 'none' || kind === 'solid' || kind === 'gradient') return kind;
  return undefined;
}

/**
 * No / solid / gradient fill, with its color, transparency or stops, as the
 * outline reports them, so undo and other people's edits show. Each edit
 * sends only the setting it changes; the caller merges it into each
 * target's own fill (`mergeFill`). A setting the selection does not share
 * shows blank.
 */
function FillControls(props: {
  colors: PaneColors;
  kind: FillKind | undefined;
  /** `#RRGGBB` of the effective fill, if every target shares it. */
  color: string | undefined;
  /** Percent, if every target shares it. */
  transparency: number | undefined;
  /**
   * A gradient's first and last stop and angle, where every target shares
   * them; `linear` when every target's gradient is linear, the only kind
   * these controls can rewrite without changing its shape.
   */
  gradient: { linear: boolean; start?: string; end?: string; angle?: number };
  /** Applies one edit; edits sharing `group` (one slider drag) are one undo step. */
  apply: (patch: FillPatch | null, group?: string) => unknown;
  /** Lets commands wait for a transparency drag's queued values. */
  registerPending?: (flush: () => Promise<unknown>) => () => void;
  /** Offers "Follow the layout's background" (the slide background). */
  allowReset?: boolean;
  /** The slide shows its layout's background. */
  inherited?: boolean;
  disabled?: boolean;
}) {
  const send = async (patch: FillPatch | null, group?: string) => {
    await props.apply(patch, group);
  };
  const run = (patch: FillPatch | null) =>
    fireAndForget(send(patch), 'pptx-editor');
  return (
    <>
      <PaneChoice<FillChoice>
        label="Fill"
        value={fillChoice(props.kind)}
        disabled={props.disabled}
        options={[
          { value: 'none', label: 'No fill' },
          { value: 'solid', label: 'Solid' },
          { value: 'gradient', label: 'Gradient' },
        ]}
        onChange={(kind) => run({ kind })}
      />
      <Show when={props.kind === 'picture' || props.kind === 'pattern'}>
        <p class="text-ink-muted text-xs">
          {props.kind === 'picture' ? 'Picture fill' : 'Pattern fill'}
        </p>
      </Show>
      <Show when={props.allowReset}>
        <PaneCheckbox
          label="Follow the layout's background"
          checked={!!props.inherited}
          disabled={props.disabled || props.inherited}
          testId="pptx-background-reset"
          onChange={(checked) => {
            if (checked) run(null);
          }}
        />
      </Show>
      <Show when={props.kind === 'solid'}>
        <PaneColor
          label="Color"
          value={props.color}
          colors={props.colors}
          disabled={props.disabled}
          testId="pptx-pane-fill-color"
          onPick={(color) => run({ kind: 'solid', color })}
        />
        <PaneSlider
          label="Transparency"
          value={props.transparency}
          min={0}
          max={100}
          unit="%"
          disabled={props.disabled}
          testId="pptx-pane-fill-transparency"
          registerPending={props.registerPending}
          onApply={(v, group) =>
            send({ kind: 'solid', alpha: v > 0 ? 1 - v / 100 : null }, group)
          }
        />
      </Show>
      <Show when={props.kind === 'gradient' && !props.gradient.linear}>
        <p class="text-ink-muted text-xs">Radial gradient</p>
      </Show>
      <Show when={props.kind === 'gradient' && props.gradient.linear}>
        <PaneColor
          label="Start color"
          value={props.gradient.start}
          colors={props.colors}
          disabled={props.disabled}
          onPick={(color) =>
            run({ kind: 'gradient', stop: { at: 'start', color } })
          }
        />
        <PaneColor
          label="End color"
          value={props.gradient.end}
          colors={props.colors}
          disabled={props.disabled}
          onPick={(color) =>
            run({ kind: 'gradient', stop: { at: 'end', color } })
          }
        />
        <PaneNumber
          label="Angle"
          unit="°"
          value={props.gradient.angle}
          min={0}
          max={359}
          disabled={props.disabled}
          testId="pptx-pane-fill-angle"
          onCommit={(angle) => run({ kind: 'gradient', angle })}
        />
      </Show>
    </>
  );
}

/** The format pane's tabs, as PowerPoint's icons. */
function FormatTabs(props: {
  section: PaneSection;
  pictures: boolean;
  onSection: (section: PaneSection) => void;
}) {
  const options = createMemo(() => [
    { value: 'shape' as const, label: 'Fill & line', icon: PaintBucket },
    { value: 'effects' as const, label: 'Effects', icon: Sparkle },
    { value: 'size' as const, label: 'Size & position', icon: FrameCorners },
    ...(props.pictures
      ? [{ value: 'picture' as const, label: 'Picture', icon: ImageIcon }]
      : []),
    { value: 'text' as const, label: 'Text box', icon: TextAa },
  ]);
  return (
    <Tabs<PaneSection>
      aria-label="Format"
      size="md"
      iconOnly
      fullWidth
      options={options()}
      value={props.section}
      onChange={props.onSection}
    />
  );
}

export function FormatPane(props: {
  section: PaneSection;
  onSection: (section: PaneSection) => void;
  onClose: () => void;
  env: RibbonEnv;
}) {
  const env = props.env;
  const c = env.commands;
  const ro = () => env.readonly();
  const shapes = () => env.selection();
  const one = () => (shapes().length === 1 ? shapes()[0] : undefined);
  const bounds = () => unionBounds(shapes().map(boxOf));
  const [lockAspect, setLockAspect] = createSignal(false);
  const colors = (): PaneColors => ({
    themeColors: env.deck()?.themeColors ?? [],
    themeGrid: env.themeGrid(),
    standard: env.standardColors,
  });
  const pictures = () =>
    shapes().length > 0 && shapes().every((s) => s.kind === 'picture');
  // A memo, so the tabs rebuild only when a Picture tab comes or goes.
  const anyPicture = createMemo(() =>
    shapes().some((s) => s.kind === 'picture')
  );
  const lineValue = <K extends 'color' | 'width' | 'dash' | 'head' | 'tail'>(
    key: K
  ) => shared(shapes(), (s) => s.line?.[key]);
  const lineKind = () => {
    const none = shared(shapes(), (s) => s.line?.none);
    if (none === undefined) return undefined;
    return none ? 'none' : 'solid';
  };
  const body = <K extends keyof BodyOutline>(key: K) =>
    shared(shapes(), (s) => s.body?.[key]);
  const inset = (index: number) =>
    shared(shapes(), (s) => s.body?.insets[index]);
  /** Sets one margin, keeping each shape's other three. */
  const setInset = (index: number, value: number) =>
    c.bodyEach((shape) => {
      if (!shape.body) return undefined;
      const insets = [...shape.body.insets] as [number, number, number, number];
      insets[index] = value;
      return { insets };
    });
  /** The selected shapes' ids, to start the Effects sections afresh per selection. */
  const selectionKey = () =>
    shapes().length > 0
      ? shapes()
          .map((x) => x.id)
          .join(',')
      : undefined;
  // A new array makes the Select re-assert its value; rebuild only when the
  // direction (and with it the offered choices) changes.
  const directionOptions = createMemo(() =>
    directionChoices(c.textDirection()).map((d) => ({
      value: d.value,
      label: d.label,
    }))
  );
  const title = () =>
    props.section === 'background'
      ? 'Format background'
      : props.section === 'text'
        ? 'Format text'
        : pictures()
          ? 'Format picture'
          : 'Format shape';
  const background = () => env.slide()?.background;
  return (
    <PaneShell
      title={title()}
      testId="pptx-format-pane"
      onClose={props.onClose}
      tabs={
        props.section === 'background' ? undefined : (
          <FormatTabs
            section={props.section}
            pictures={anyPicture()}
            onSection={props.onSection}
          />
        )
      }
    >
      <Show when={props.section !== 'background' && shapes().length === 0}>
        <p class="p-4 text-ink-muted text-xs">Select a shape to format it.</p>
      </Show>
      <Show
        when={
          props.section === 'shape' && shapes().length > 0
            ? shapes()
                .map((x) => x.id)
                .join(',')
            : undefined
        }
        keyed
      >
        <PaneGroup title="Fill" testId="pptx-pane-fill">
          <FillControls
            colors={colors()}
            kind={shared(shapes(), (s) => s.fillKind)}
            color={shared(shapes(), (s) => s.fill)}
            transparency={shared(shapes(), (s) => transparencyOf(s.fillAlpha))}
            gradient={{
              linear: shapes().every(
                (s) => s.fillGradient?.angle !== undefined
              ),
              start: shared(shapes(), (s) => s.fillGradient?.colors[0]),
              end: shared(shapes(), (s) => s.fillGradient?.colors.at(-1)),
              angle: shared(shapes(), (s) => s.fillGradient?.angle),
            }}
            disabled={ro()}
            registerPending={c.registerPending}
            apply={(patch, group) =>
              patch
                ? c.setFillEach(
                    (s) =>
                      mergeFill(patch, {
                        kind: s.fillKind,
                        color: s.fill ?? s.fillGradient?.colors[0],
                        alpha: s.fillAlpha,
                        gradient: s.fillGradient,
                      }),
                    group
                  )
                : null
            }
          />
        </PaneGroup>
        <PaneGroup title="Line" testId="pptx-pane-line">
          <PaneChoice<'none' | 'solid'>
            label="Line"
            value={lineKind()}
            disabled={ro()}
            options={[
              { value: 'none', label: 'No line' },
              { value: 'solid', label: 'Solid line' },
            ]}
            onChange={(k) =>
              fireAndForget(
                k === 'none'
                  ? c.setLine({ none: true })
                  : // Each shape keeps a color it has; one without gets tx1.
                    c.setLineEach((s) => ({
                      color:
                        (!s.line?.none && s.line?.color?.replace('#', '')) ||
                        'tx1',
                      width: s.line?.width ?? 0.75,
                    })),
                'pptx-editor'
              )
            }
          />
          <Show when={lineKind() !== 'none'}>
            <PaneColor
              label="Color"
              value={lineValue('color')}
              colors={colors()}
              disabled={ro()}
              testId="pptx-pane-line-color"
              onPick={(color) =>
                fireAndForget(c.setLine({ color }), 'pptx-editor')
              }
            />
            <PaneNumber
              label="Width"
              unit="pt"
              value={lineValue('width')}
              min={0}
              max={100}
              step={0.25}
              precision={2}
              disabled={ro()}
              testId="pptx-pane-line-width"
              onCommit={(width) =>
                fireAndForget(c.setLine({ width }), 'pptx-editor')
              }
            />
            <PaneSelect
              label="Dash type"
              value={lineValue('dash')}
              options={DASH_OPTIONS}
              preview={(dash) => <DashPreview dash={dash} />}
              disabled={ro()}
              testId="pptx-pane-line-dash"
              onChange={(dash) =>
                fireAndForget(c.setLine({ dash }), 'pptx-editor')
              }
            />
            <PaneSelect
              label="Begin arrow"
              value={lineValue('head')}
              options={ARROW_OPTIONS}
              preview={(head) => <ArrowPreview head={head} at="start" />}
              disabled={ro()}
              testId="pptx-pane-line-head"
              onChange={(head) =>
                fireAndForget(c.setLine({ head }), 'pptx-editor')
              }
            />
            <PaneSelect
              label="End arrow"
              value={lineValue('tail')}
              options={ARROW_OPTIONS}
              preview={(tail) => <ArrowPreview head={tail} at="end" />}
              disabled={ro()}
              testId="pptx-pane-line-tail"
              onChange={(tail) =>
                fireAndForget(c.setLine({ tail }), 'pptx-editor')
              }
            />
          </Show>
        </PaneGroup>
      </Show>
      <Show when={props.section === 'effects' && selectionKey()} keyed>
        <EffectsPaneSections env={env} />
      </Show>
      <Show when={props.section === 'picture' && shapes().length > 0}>
        <PicturePaneSections env={env} />
      </Show>
      <Show when={props.section === 'size' && shapes().length > 0}>
        <PaneGroup title="Size">
          <PaneNumber
            label="Height"
            unit="pt"
            value={bounds()?.h}
            min={1}
            max={10000}
            disabled={ro()}
            testId="pptx-pane-height"
            onCommit={(h) => {
              const b = bounds();
              c.resize(
                lockAspect() && b && b.h > 0 ? { h, w: (b.w * h) / b.h } : { h }
              );
            }}
          />
          <PaneNumber
            label="Width"
            unit="pt"
            value={bounds()?.w}
            min={1}
            max={10000}
            disabled={ro()}
            testId="pptx-pane-width"
            onCommit={(w) => {
              const b = bounds();
              c.resize(
                lockAspect() && b && b.w > 0 ? { w, h: (b.h * w) / b.w } : { w }
              );
            }}
          />
          <PaneNumber
            label="Rotation"
            unit="°"
            value={one()?.rotation}
            min={-360}
            max={360}
            disabled={ro() || !one()}
            onCommit={(r) => fireAndForget(c.setRotation(r), 'pptx-editor')}
          />
          <PaneCheckbox
            label="Lock aspect ratio"
            checked={lockAspect()}
            onChange={setLockAspect}
          />
        </PaneGroup>
        <PaneGroup title="Position">
          <PaneNumber
            label="Horizontal"
            unit="pt"
            value={one()?.x}
            min={-10000}
            max={10000}
            disabled={ro() || !one()}
            onCommit={(x) => fireAndForget(c.move({ x }), 'pptx-editor')}
          />
          <PaneNumber
            label="Vertical"
            unit="pt"
            value={one()?.y}
            min={-10000}
            max={10000}
            disabled={ro() || !one()}
            onCommit={(y) => fireAndForget(c.move({ y }), 'pptx-editor')}
          />
        </PaneGroup>
        <Show when={one()}>
          {(shape) => (
            <PaneGroup title="Alt text">
              <textarea
                aria-label="Alt text"
                data-testid="pptx-alt-text"
                placeholder="Describe this object for people who can't see it"
                class="h-20 resize-none rounded-md border border-edge-muted bg-input p-2 text-ink text-xs outline-none focus:border-accent"
                disabled={ro()}
                value={shape().altText ?? ''}
                onKeyDown={(e) => e.stopPropagation()}
                onBlur={(e) => {
                  const text = e.currentTarget.value;
                  if (text !== (shape().altText ?? ''))
                    fireAndForget(c.setAltText(text), 'pptx-editor');
                }}
              />
            </PaneGroup>
          )}
        </Show>
      </Show>
      <Show when={props.section === 'text' && shapes().length > 0}>
        <PaneGroup title="Text box">
          <PaneSelect
            label="Vertical alignment"
            value={body('anchor')}
            options={[
              { value: 'top', label: 'Top' },
              { value: 'middle', label: 'Middle' },
              { value: 'bottom', label: 'Bottom' },
            ]}
            disabled={ro()}
            testId="pptx-pane-anchor"
            onChange={(anchor) =>
              fireAndForget(c.body({ anchor }), 'pptx-editor')
            }
          />
          <PaneSelect<TextDirection>
            label="Text direction"
            value={c.textDirection()}
            disabled={ro()}
            testId="pptx-pane-text-direction"
            options={directionOptions()}
            onChange={(d) =>
              fireAndForget(c.setTextDirection(d), 'pptx-editor')
            }
          />
          <PaneSelect
            label="Autofit"
            value={body('autofit')}
            options={[
              { value: 'none', label: 'Off' },
              { value: 'shrink', label: 'Shrink text' },
              { value: 'resize', label: 'Resize shape' },
            ]}
            disabled={ro()}
            testId="pptx-pane-autofit"
            onChange={(autofit) =>
              fireAndForget(c.body({ autofit }), 'pptx-editor')
            }
          />
          <For
            each={
              [
                ['Left margin', 0],
                ['Right margin', 2],
                ['Top margin', 1],
                ['Bottom margin', 3],
              ] as [string, number][]
            }
          >
            {([label, index]) => (
              <PaneNumber
                label={label}
                unit="pt"
                value={inset(index)}
                min={0}
                max={500}
                disabled={ro() || !shapes().some((s) => s.body)}
                onCommit={(v) =>
                  fireAndForget(setInset(index, v), 'pptx-editor')
                }
              />
            )}
          </For>
          <PaneNumber
            label="Columns"
            value={body('columns')}
            min={1}
            max={16}
            precision={0}
            disabled={ro()}
            onCommit={(columns) =>
              fireAndForget(c.body({ columns }), 'pptx-editor')
            }
          />
          <PaneCheckbox
            label="Wrap text in shape"
            checked={body('wrap') ?? true}
            disabled={ro()}
            onChange={(wrap) => fireAndForget(c.body({ wrap }), 'pptx-editor')}
          />
        </PaneGroup>
        <PaneGroup title="Paragraph">
          <PaneSelect<ParagraphAlign>
            label="Alignment"
            value={
              ALIGN_OPTIONS.find((o) => o.value === c.format().align)?.value
            }
            disabled={ro()}
            options={ALIGN_OPTIONS}
            onChange={(a) => fireAndForget(c.align(a), 'pptx-editor')}
          />
          <PaneNumber
            label="Before text"
            unit="pt"
            value={undefined}
            min={0}
            max={1000}
            disabled={ro()}
            onCommit={(marginLeft) =>
              fireAndForget(c.paragraphs?.({ marginLeft }), 'pptx-editor')
            }
          />
          <PaneNumber
            label="First line"
            unit="pt"
            value={undefined}
            min={-1000}
            max={1000}
            disabled={ro()}
            onCommit={(indent) =>
              fireAndForget(c.paragraphs?.({ indent }), 'pptx-editor')
            }
          />
          <PaneNumber
            label="Space before"
            unit="pt"
            value={undefined}
            min={0}
            max={1000}
            disabled={ro()}
            onCommit={(v) =>
              fireAndForget(c.spacing(v, undefined), 'pptx-editor')
            }
          />
          <PaneNumber
            label="Space after"
            unit="pt"
            value={undefined}
            min={0}
            max={1000}
            disabled={ro()}
            onCommit={(v) =>
              fireAndForget(c.spacing(undefined, v), 'pptx-editor')
            }
          />
          <PaneNumber
            label="Line spacing"
            unit="×"
            value={undefined}
            min={0.5}
            max={10}
            step={0.1}
            precision={2}
            disabled={ro()}
            onCommit={(v) => fireAndForget(c.lineSpacing(v), 'pptx-editor')}
          />
        </PaneGroup>
      </Show>
      <Show when={props.section === 'background'}>
        <Show when={env.slide()?.id} keyed>
          <PaneGroup title="Fill" testId="pptx-pane-background">
            <FillControls
              colors={colors()}
              kind={background()?.kind}
              color={background()?.color}
              transparency={transparencyOf(background()?.alpha)}
              gradient={{
                linear: background()?.gradient?.angle !== undefined,
                start: background()?.gradient?.colors[0],
                end: background()?.gradient?.colors.at(-1),
                angle: background()?.gradient?.angle,
              }}
              inherited={background()?.own === false}
              allowReset
              disabled={ro()}
              registerPending={c.registerPending}
              apply={(patch, group) =>
                c.setBackground(
                  patch && mergeFill(patch, background() ?? {}),
                  false,
                  group
                )
              }
            />
          </PaneGroup>
        </Show>
        <div class="flex gap-2 px-4 py-3">
          <Button
            size="sm"
            variant="secondary"
            disabled={ro()}
            onClick={() => c.applyBackgroundToAll()}
          >
            Apply to all
          </Button>
        </div>
      </Show>
    </PaneShell>
  );
}
