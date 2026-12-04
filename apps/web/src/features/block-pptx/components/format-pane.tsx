/**
 * The format pane, docked right of the slide as in PowerPoint: fill and
 * line, size and position, text box and paragraph settings, and the slide
 * background.
 */

import type { FillSpec, TextDirection } from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import X from '@icon/system/regular/x.svg';
import { Popover } from '@kobalte/core/popover';
import { Telemetry } from '@macro-inc/observability';
import { Button } from '@ui/components/Button';
import { createSignal, For, type JSX, onCleanup, Show } from 'solid-js';
import { boxOf } from '../core/geometry';
import { swatchCss } from '../core/palette';
import { unionBounds } from '../core/selection';
import { directionChoices } from '../core/text-direction';
import { createLatestSender } from '../primitives/create-latest-sender';
import { EffectsPaneSections, PicturePaneSections } from './effects-pane';
import { ColorPicker, NumberField } from './ribbon/controls';
import type { RibbonEnv } from './ribbon/ribbon';

export type PaneSection =
  | 'shape'
  | 'effects'
  | 'size'
  | 'picture'
  | 'text'
  | 'background';

function Section(props: {
  title: string;
  children: JSX.Element;
  open?: boolean;
}) {
  const [open, setOpen] = createSignal(props.open ?? true);
  return (
    <div class="border-edge-muted border-b py-2">
      <button
        type="button"
        class="flex w-full items-center gap-1 px-3 py-1 font-semibold text-ink text-xs"
        aria-expanded={open()}
        onClick={() => setOpen((o) => !o)}
      >
        <span class="inline-block w-3 text-ink-muted">
          {open() ? '▾' : '▸'}
        </span>
        {props.title}
      </button>
      <Show when={open()}>
        <div class="flex flex-col gap-2 px-3 pt-1 pb-1">{props.children}</div>
      </Show>
    </div>
  );
}

function Row(props: { label: string; children: JSX.Element }) {
  return (
    <div class="flex items-center justify-between gap-2 text-xs">
      <span class="text-ink-muted">{props.label}</span>
      <div class="flex items-center gap-1">{props.children}</div>
    </div>
  );
}

function Choice<T extends string>(props: {
  name: string;
  value: T | undefined;
  options: [T, string][];
  onChange: (value: T) => void;
  disabled?: boolean;
}) {
  return (
    <div class="flex flex-col gap-1" role="radiogroup" aria-label={props.name}>
      <For each={props.options}>
        {([value, label]) => (
          <label class="flex items-center gap-2 text-xs">
            <input
              type="radio"
              name={props.name}
              class="accent-accent"
              disabled={props.disabled}
              checked={props.value === value}
              onChange={() => props.onChange(value)}
            />
            {label}
          </label>
        )}
      </For>
    </div>
  );
}

function Select(props: {
  label: string;
  value: string | undefined;
  options: [string, string][];
  onChange: (value: string) => void;
  disabled?: boolean;
  testId?: string;
}) {
  return (
    <select
      aria-label={props.label}
      data-testid={props.testId}
      class="h-7 rounded-md border border-edge-muted bg-input px-1 text-ink text-xs"
      disabled={props.disabled}
      value={props.value ?? ''}
      onChange={(e) => props.onChange(e.currentTarget.value)}
    >
      <Show when={props.value === undefined}>
        <option value="" disabled>
          —
        </option>
      </Show>
      <For each={props.options}>
        {([value, label]) => <option value={value}>{label}</option>}
      </For>
    </select>
  );
}

/** A swatch button opening the color picker. */
function ColorButton(props: {
  env: RibbonEnv;
  label: string;
  value: string | undefined;
  onPick: (value: string) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = createSignal(false);
  const css = () =>
    swatchCss(props.value, props.env.deck()?.themeColors ?? []) ??
    'transparent';
  return (
    <Popover
      open={open()}
      onOpenChange={setOpen}
      placement="bottom-end"
      gutter={4}
    >
      <Popover.Trigger
        class="flex h-7 items-center gap-1 rounded-md border border-edge-muted bg-input px-1.5 text-xs disabled:opacity-50"
        aria-label={props.label}
        disabled={props.disabled}
      >
        <span
          class="size-4 rounded-sm border border-edge-muted"
          style={{ background: css() }}
        />
        <span class="text-ink-muted">▾</span>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content class="menu-surface z-action-menu p-2 outline-none">
          <ColorPicker
            themeGrid={props.env.themeGrid()}
            standard={props.env.standardColors}
            onPick={(v) => {
              setOpen(false);
              if (v) props.onPick(v);
            }}
          />
        </Popover.Content>
      </Popover.Portal>
    </Popover>
  );
}

function FillControls(props: {
  env: RibbonEnv;
  current?: string;
  /** Applies a fill; edits sharing `group` (one slider drag) are one undo step. */
  apply: (fill: FillSpec | null, group?: string) => unknown;
  allowReset?: boolean;
  disabled?: boolean;
}) {
  const [kind, setKind] = createSignal<'none' | 'solid' | 'gradient' | 'reset'>(
    props.current ? 'solid' : 'none'
  );
  const [color, setColor] = createSignal(
    props.current?.replace('#', '') ?? 'accent1'
  );
  const [transparency, setTransparency] = createSignal(0);
  const [stops, setStops] = createSignal<[string, string]>(['accent1', 'bg1']);
  const [angle, setAngle] = createSignal(90);
  const applyFill = async (fill: FillSpec | null, group?: string) => {
    await props.apply(fill, group);
  };
  const run = (fill: FillSpec | null) =>
    fireAndForget(applyFill(fill), 'pptx-editor');
  const solidSpec = (): FillSpec => ({
    kind: 'solid',
    color: color(),
    ...(transparency() > 0 ? { alpha: 1 - transparency() / 100 } : {}),
  });
  const solid = () => run(solidSpec());
  // Transparency applies while it is dragged, one undo step per drag.
  let drag: string | undefined;
  const live = createLatestSender(
    (group: string | undefined) => applyFill(solidSpec(), group),
    (error) => Telemetry.error(error, { surface: 'pptx-editor' })
  );
  onCleanup(props.env.commands.registerPending(() => live.flush()));
  const gradient = () =>
    run({ kind: 'gradient', colors: [...stops()], angle: angle() });
  return (
    <>
      <Choice
        name="fill"
        disabled={props.disabled}
        value={kind()}
        options={[
          ...(props.allowReset
            ? ([['reset', 'Layout background']] as ['reset', string][])
            : []),
          ['none', 'No fill'],
          ['solid', 'Solid fill'],
          ['gradient', 'Gradient fill'],
        ]}
        onChange={(k) => {
          setKind(k);
          if (k === 'none') run({ kind: 'none' });
          else if (k === 'reset') run(null);
          else if (k === 'solid') solid();
          else gradient();
        }}
      />
      <Show when={kind() === 'solid'}>
        <Row label="Color">
          <ColorButton
            env={props.env}
            label="Fill color"
            value={color()}
            disabled={props.disabled}
            onPick={(v) => {
              setColor(v);
              solid();
            }}
          />
        </Row>
        <Row label="Transparency">
          <input
            type="range"
            min={0}
            max={100}
            aria-label="Transparency"
            class="w-24 accent-accent"
            value={transparency()}
            disabled={props.disabled}
            onPointerDown={() => {
              drag = `fill-transparency:${crypto.randomUUID()}`;
            }}
            onInput={(e) => {
              setTransparency(Number(e.currentTarget.value));
              live.push(drag);
            }}
            onChange={() => {
              drag = undefined;
            }}
          />
          <span class="w-8 text-right tabular-nums">{transparency()}%</span>
        </Row>
      </Show>
      <Show when={kind() === 'gradient'}>
        <Row label="Start color">
          <ColorButton
            env={props.env}
            label="Gradient start"
            value={stops()[0]}
            disabled={props.disabled}
            onPick={(v) => {
              setStops([v, stops()[1]]);
              gradient();
            }}
          />
        </Row>
        <Row label="End color">
          <ColorButton
            env={props.env}
            label="Gradient end"
            value={stops()[1]}
            disabled={props.disabled}
            onPick={(v) => {
              setStops([stops()[0], v]);
              gradient();
            }}
          />
        </Row>
        <Row label="Angle">
          <NumberField
            label="Gradient angle"
            unit="°"
            value={angle()}
            min={0}
            max={359}
            disabled={props.disabled}
            onCommit={(v) => {
              setAngle(v);
              gradient();
            }}
          />
        </Row>
      </Show>
    </>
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
  const bounds = () => {
    const b = unionBounds(shapes().map(boxOf));
    return b;
  };
  const [lockAspect, setLockAspect] = createSignal(false);
  const [lineKind, setLineKind] = createSignal<'none' | 'solid' | undefined>();
  const pictures = () =>
    shapes().length > 0 && shapes().every((s) => s.kind === 'picture');
  const title = () =>
    props.section === 'background'
      ? 'Format background'
      : props.section === 'text'
        ? 'Format text'
        : pictures()
          ? 'Format picture'
          : 'Format shape';
  return (
    <aside
      class="flex w-72 shrink-0 flex-col border-edge-muted border-l bg-panel"
      data-testid="pptx-format-pane"
      aria-label={title()}
    >
      <div class="flex h-9 items-center justify-between border-edge-muted border-b px-3">
        <span class="font-semibold text-ink text-sm">{title()}</span>
        <Button
          aria-label="Close"
          tooltip="Close"
          size="icon-xs"
          variant="ghost"
          onClick={props.onClose}
        >
          <X class="size-3 touch:size-6 shrink-0 pointer-events-none" />
        </Button>
      </div>
      <Show when={props.section !== 'background'}>
        <div class="flex gap-1 border-edge-muted border-b px-2 py-1.5">
          <For
            each={
              [
                ['shape', 'Fill & line'],
                ['effects', 'Effects'],
                ['size', 'Size'],
                ...(shapes().some((s) => s.kind === 'picture')
                  ? [['picture', 'Picture']]
                  : []),
                ['text', 'Text'],
              ] as [PaneSection, string][]
            }
          >
            {([section, label]) => (
              <button
                type="button"
                class="rounded-md px-2 py-1 text-xs"
                classList={{
                  'bg-accent-bg text-accent': props.section === section,
                  'text-ink-muted hover:bg-ink/5': props.section !== section,
                }}
                data-testid={`pptx-pane-tab-${section}`}
                onClick={() => props.onSection(section)}
              >
                {label}
              </button>
            )}
          </For>
        </div>
      </Show>
      <div class="min-h-0 flex-1 overflow-y-auto">
        <Show when={props.section !== 'background' && shapes().length === 0}>
          <p class="p-3 text-ink-muted text-xs">Select a shape to format it.</p>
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
          <Section title="Fill">
            <FillControls
              env={env}
              current={one()?.fill}
              disabled={ro()}
              apply={(fill, group) => (fill ? c.setFill(fill, group) : null)}
            />
          </Section>
          <Section title="Line">
            <Choice
              name="line"
              disabled={ro()}
              value={lineKind()}
              options={[
                ['none', 'No line'],
                ['solid', 'Solid line'],
              ]}
              onChange={(k) => {
                setLineKind(k);
                fireAndForget(
                  c.setLine(k === 'none' ? { none: true } : { width: 1 }),
                  'pptx-editor'
                );
              }}
            />
            <Row label="Color">
              <ColorButton
                env={env}
                label="Line color"
                value={undefined}
                disabled={ro()}
                onPick={(color) => {
                  setLineKind('solid');
                  fireAndForget(c.setLine({ color }), 'pptx-editor');
                }}
              />
            </Row>
            <Row label="Width">
              <NumberField
                label="Line width"
                unit="pt"
                value={undefined}
                min={0}
                max={100}
                step={0.25}
                precision={2}
                disabled={ro()}
                onCommit={(width) =>
                  fireAndForget(c.setLine({ width }), 'pptx-editor')
                }
              />
            </Row>
            <Row label="Dash type">
              <Select
                label="Dash type"
                value={undefined}
                disabled={ro()}
                options={[
                  ['solid', 'Solid'],
                  ['sysDot', 'Round dot'],
                  ['sysDash', 'Square dot'],
                  ['dash', 'Dash'],
                  ['dashDot', 'Dash dot'],
                  ['lgDash', 'Long dash'],
                  ['lgDashDot', 'Long dash dot'],
                ]}
                onChange={(dash) =>
                  fireAndForget(c.setLine({ dash }), 'pptx-editor')
                }
              />
            </Row>
            <Row label="Begin arrow">
              <Select
                label="Begin arrow"
                value={undefined}
                disabled={ro()}
                options={[
                  ['none', 'None'],
                  ['triangle', 'Arrow'],
                  ['stealth', 'Stealth'],
                  ['diamond', 'Diamond'],
                  ['oval', 'Oval'],
                  ['arrow', 'Open arrow'],
                ]}
                onChange={(head) =>
                  fireAndForget(c.setLine({ head }), 'pptx-editor')
                }
              />
            </Row>
            <Row label="End arrow">
              <Select
                label="End arrow"
                value={undefined}
                disabled={ro()}
                options={[
                  ['none', 'None'],
                  ['triangle', 'Arrow'],
                  ['stealth', 'Stealth'],
                  ['diamond', 'Diamond'],
                  ['oval', 'Oval'],
                  ['arrow', 'Open arrow'],
                ]}
                onChange={(tail) =>
                  fireAndForget(c.setLine({ tail }), 'pptx-editor')
                }
              />
            </Row>
          </Section>
        </Show>
        <Show when={props.section === 'effects' && shapes().length > 0}>
          <EffectsPaneSections env={env} />
        </Show>
        <Show when={props.section === 'picture' && shapes().length > 0}>
          <PicturePaneSections env={env} />
        </Show>
        <Show when={props.section === 'size' && shapes().length > 0}>
          <Section title="Size">
            <Row label="Height">
              <NumberField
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
                    lockAspect() && b && b.h > 0
                      ? { h, w: (b.w * h) / b.h }
                      : { h }
                  );
                }}
              />
            </Row>
            <Row label="Width">
              <NumberField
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
                    lockAspect() && b && b.w > 0
                      ? { w, h: (b.h * w) / b.w }
                      : { w }
                  );
                }}
              />
            </Row>
            <Row label="Rotation">
              <NumberField
                label="Rotation"
                unit="°"
                value={one()?.rotation}
                min={-360}
                max={360}
                disabled={ro() || !one()}
                onCommit={(r) => fireAndForget(c.setRotation(r), 'pptx-editor')}
              />
            </Row>
            <label class="flex items-center gap-2 text-xs">
              <input
                type="checkbox"
                class="accent-accent"
                checked={lockAspect()}
                onChange={(e) => setLockAspect(e.currentTarget.checked)}
              />
              Lock aspect ratio
            </label>
          </Section>
          <Show when={one()}>
            {(shape) => (
              <Section title="Alt text">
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
              </Section>
            )}
          </Show>
          <Section title="Position">
            <Row label="Horizontal">
              <NumberField
                label="Horizontal position"
                unit="pt"
                value={one()?.x}
                min={-10000}
                max={10000}
                disabled={ro() || !one()}
                onCommit={(x) => fireAndForget(c.move({ x }), 'pptx-editor')}
              />
            </Row>
            <Row label="Vertical">
              <NumberField
                label="Vertical position"
                unit="pt"
                value={one()?.y}
                min={-10000}
                max={10000}
                disabled={ro() || !one()}
                onCommit={(y) => fireAndForget(c.move({ y }), 'pptx-editor')}
              />
            </Row>
          </Section>
        </Show>
        <Show when={props.section === 'text' && shapes().length > 0}>
          <Section title="Text box">
            <Row label="Text direction">
              <Select
                label="Text direction"
                value={c.textDirection()}
                disabled={ro()}
                testId="pptx-pane-text-direction"
                options={directionChoices(c.textDirection()).map((d) => [
                  d.value,
                  d.label,
                ])}
                onChange={(d) =>
                  fireAndForget(
                    c.setTextDirection(d as TextDirection),
                    'pptx-editor'
                  )
                }
              />
            </Row>
            <Row label="Vertical alignment">
              <Select
                label="Vertical alignment"
                value={undefined}
                disabled={ro()}
                options={[
                  ['top', 'Top'],
                  ['middle', 'Middle'],
                  ['bottom', 'Bottom'],
                ]}
                onChange={(anchor) =>
                  fireAndForget(
                    c.body({ anchor: anchor as 'top' | 'middle' | 'bottom' }),
                    'pptx-editor'
                  )
                }
              />
            </Row>
            <Choice
              name="autofit"
              disabled={ro()}
              value={undefined}
              options={[
                ['none', 'Do not autofit'],
                ['shrink', 'Shrink text on overflow'],
                ['resize', 'Resize shape to fit text'],
              ]}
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
                <Row label={label}>
                  <NumberField
                    label={label}
                    unit="pt"
                    value={undefined}
                    min={0}
                    max={500}
                    disabled={ro()}
                    onCommit={(v) => {
                      const insets: [number, number, number, number] = [
                        7.2, 3.6, 7.2, 3.6,
                      ];
                      insets[index] = v;
                      fireAndForget(c.body({ insets }), 'pptx-editor');
                    }}
                  />
                </Row>
              )}
            </For>
            <label class="flex items-center gap-2 text-xs">
              <input
                type="checkbox"
                class="accent-accent"
                disabled={ro()}
                onChange={(e) =>
                  fireAndForget(
                    c.body({ wrap: e.currentTarget.checked }),
                    'pptx-editor'
                  )
                }
              />
              Wrap text in shape
            </label>
            <Row label="Columns">
              <NumberField
                label="Columns"
                value={undefined}
                min={1}
                max={16}
                precision={0}
                disabled={ro()}
                onCommit={(columns) =>
                  fireAndForget(c.body({ columns }), 'pptx-editor')
                }
              />
            </Row>
          </Section>
          <Section title="Paragraph">
            <Row label="Alignment">
              <Select
                label="Alignment"
                value={c.format().align}
                disabled={ro()}
                options={[
                  ['left', 'Left'],
                  ['center', 'Centered'],
                  ['right', 'Right'],
                  ['justify', 'Justified'],
                  ['distributed', 'Distributed'],
                ]}
                onChange={(a) =>
                  fireAndForget(
                    c.align(a as 'left' | 'center' | 'right' | 'justify'),
                    'pptx-editor'
                  )
                }
              />
            </Row>
            <Row label="Before text">
              <NumberField
                label="Indent before text"
                unit="pt"
                value={undefined}
                min={0}
                max={1000}
                disabled={ro()}
                onCommit={(marginLeft) =>
                  fireAndForget(c.paragraphs?.({ marginLeft }), 'pptx-editor')
                }
              />
            </Row>
            <Row label="First line">
              <NumberField
                label="First line indent"
                unit="pt"
                value={undefined}
                min={-1000}
                max={1000}
                disabled={ro()}
                onCommit={(indent) =>
                  fireAndForget(c.paragraphs?.({ indent }), 'pptx-editor')
                }
              />
            </Row>
            <Row label="Space before">
              <NumberField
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
            </Row>
            <Row label="Space after">
              <NumberField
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
            </Row>
            <Row label="Line spacing">
              <NumberField
                label="Line spacing (multiple)"
                unit="×"
                value={undefined}
                min={0.5}
                max={10}
                step={0.1}
                precision={2}
                disabled={ro()}
                onCommit={(v) => fireAndForget(c.lineSpacing(v), 'pptx-editor')}
              />
            </Row>
          </Section>
        </Show>
        <Show when={props.section === 'background'}>
          <Section title="Fill">
            <FillControls
              env={env}
              allowReset
              disabled={ro()}
              apply={(fill, group) => c.setBackground(fill, false, group)}
            />
          </Section>
          <div class="flex gap-2 p-3">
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
      </div>
    </aside>
  );
}
