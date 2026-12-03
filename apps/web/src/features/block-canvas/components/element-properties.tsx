import CopyIcon from '@icon/system/regular/copy.svg';
import AlignCenter from '@icon/system/regular/text-align-center.svg';
import AlignJustify from '@icon/system/regular/text-align-justify.svg';
import AlignLeft from '@icon/system/regular/text-align-left.svg';
import AlignRight from '@icon/system/regular/text-align-right.svg';
import TextT from '@icon/system/regular/text-t.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Button, Input } from '@ui';
import { For, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import {
  type PickedElement,
  type SourceElement,
  styleProperty,
} from '../core/artifact-source-edit';
import {
  colorToHex,
  elementLabel,
  FONT_WEIGHTS,
  firstFontFamily,
  fontFamilyValue,
  lineHeightRatio,
  pixels,
  SIZE_MODES,
  type SizeMode,
  sizeMode,
  sizeValue,
  TEXT_STYLES,
  uniformSides,
} from '../core/element-style';
import { InspectorColorField } from './inspector-color-field';
import { InspectorField } from './inspector-field';
import { InspectorNumberField } from './inspector-number-field';
import { InspectorSection } from './inspector-section';
import { InspectorSelect } from './inspector-select';

const DEFAULT_FONTS = [
  'Inter',
  'Helvetica',
  'Arial',
  'Georgia',
  'Times New Roman',
  'Courier New',
  'system-ui',
  'serif',
  'sans-serif',
  'monospace',
];

/** Elements that draw a picture or a grid rather than words. */
const NOT_TEXT = new Set([
  'img',
  'svg',
  'x-icon',
  'x-shape',
  'x-connector',
  'video',
  'iframe',
  'hr',
]);

const ALIGNMENTS = [
  { value: 'left', label: 'Left', icon: AlignLeft },
  { value: 'center', label: 'Center', icon: AlignCenter },
  { value: 'right', label: 'Right', icon: AlignRight },
  { value: 'justify', label: 'Justify', icon: AlignJustify },
] as const;

/** Attributes a component's use takes that are not its props. */
const NOT_PROPS = /^(name|style|class|id|hint-.*|data-.*)$/;

const Letter = (props: { children: string }) => (
  <span class="text-[10px] font-medium">{props.children}</span>
);

export interface ElementPropertiesProps {
  picked: PickedElement;
  source: SourceElement | undefined;
  /** Font families the deck or page loads, offered first. */
  fonts: readonly string[];
  /** Colours the source already uses. */
  colors: readonly string[];
  onStyle: (property: string, value: string | null) => void;
  onAttribute: (name: string, value: string | null) => void;
  onRetag: (tag: string) => void;
  onDuplicate: () => void;
  onRemove: () => void;
  /** Ask for a new picture for an image. */
  onReplaceImage?: () => void;
}

function SizeField(props: {
  label: 'Width' | 'Height';
  written: string | undefined;
  computed: number | undefined;
  onChange: (value: string | null) => void;
}) {
  const mode = () => sizeMode(props.written);
  return (
    <InspectorField label={props.label}>
      <div class="grid grid-cols-2 gap-1">
        <InspectorSelect<SizeMode>
          label={`${props.label} mode`}
          value={mode()}
          options={[...SIZE_MODES]}
          onChange={(next) => props.onChange(sizeValue(next, props.computed))}
        />
        <InspectorNumberField
          label={props.label}
          icon={<Letter>{props.label[0]!}</Letter>}
          value={props.computed}
          min={0}
          max={20_000}
          unit="px"
          onChange={(value) => props.onChange(`${value}px`)}
        />
      </div>
    </InspectorField>
  );
}

/** The properties panel's sections for one picked element. */
export function ElementProperties(props: ElementPropertiesProps) {
  const styles = () => props.picked.styles;
  const written = (property: string) =>
    props.source ? styleProperty(props.source.style, property) : undefined;
  const isText = () =>
    !props.picked.imported && !NOT_TEXT.has(props.picked.tag);
  const fontOptions = () => {
    const current = firstFontFamily(styles()['font-family']);
    const families = [
      ...(current ? [current] : []),
      ...props.fonts,
      ...DEFAULT_FONTS,
    ];
    return [...new Set(families)].map((family) => ({
      value: family,
      label: family,
    }));
  };
  /** The named weights, plus a numbered one the element uses (320). */
  const weightOptions = () => {
    const current = styles()['font-weight'];
    if (!current || FONT_WEIGHTS.some((weight) => weight.value === current))
      return [...FONT_WEIGHTS];
    return [...FONT_WEIGHTS, { value: current, label: current }].sort(
      (a, b) => Number(a.value) - Number(b.value)
    );
  };
  const textStyleOptions = () =>
    TEXT_STYLES.some((style) => style.value === props.picked.tag)
      ? [...TEXT_STYLES]
      : [
          { value: props.picked.tag, label: elementLabel(props.picked.tag) },
          ...TEXT_STYLES,
        ];
  const componentProps = () =>
    Object.entries(props.source?.attributes ?? {}).filter(
      ([name]) => !NOT_PROPS.test(name)
    );

  return (
    <div data-slides-element-properties>
      <div class="flex h-10 items-center justify-between gap-2 border-b border-edge-muted px-3">
        <span
          class="truncate text-xs font-medium"
          data-testid="element-properties-title"
        >
          {props.picked.imported
            ? `Component · ${props.source?.attributes.name ?? ''}`
            : elementLabel(props.picked.tag)}
        </span>
        <Show when={props.picked.path.length > 0}>
          <div class="flex items-center">
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label="Duplicate element"
              tooltip="Duplicate"
              onClick={props.onDuplicate}
            >
              <CopyIcon class="size-3.5" />
            </Button>
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label="Delete element"
              tooltip="Delete"
              onClick={props.onRemove}
            >
              <TrashIcon class="size-3.5" />
            </Button>
          </div>
        </Show>
      </div>

      <Show when={props.picked.imported}>
        <InspectorSection title="Props">
          <p class="text-[10px] text-ink-muted">
            This component is drawn from another file. Change what it is given
            here; edit its own artboard to change its design.
          </p>
          <For each={componentProps()}>
            {([name, value]) => (
              <InspectorField label={name}>
                <Input
                  size="sm"
                  aria-label={`Prop ${name}`}
                  value={value}
                  onChange={(event) =>
                    props.onAttribute(name, event.currentTarget.value)
                  }
                />
              </InspectorField>
            )}
          </For>
          <Show when={componentProps().length === 0}>
            <p class="text-xs text-ink-muted">It takes no props here.</p>
          </Show>
        </InspectorSection>
      </Show>

      <Show when={isText()}>
        <InspectorSection title="Text">
          <Show when={props.source?.bound}>
            <p class="text-[10px] text-ink-muted">
              Its words come from the component's data; style them here.
            </p>
          </Show>
          <Show when={props.picked.path.length > 0}>
            <InspectorField label="Text style">
              <InspectorSelect
                label="Text style"
                value={props.picked.tag}
                options={textStyleOptions()}
                onChange={props.onRetag}
              />
            </InspectorField>
          </Show>
          <InspectorField label="Font">
            <InspectorSelect
              label="Font family"
              value={firstFontFamily(styles()['font-family'])}
              options={fontOptions()}
              onChange={(family) =>
                props.onStyle('font-family', fontFamilyValue(family))
              }
            />
          </InspectorField>
          <div class="grid grid-cols-2 gap-2">
            <InspectorField label="Weight">
              <InspectorSelect
                label="Font weight"
                value={styles()['font-weight']}
                options={weightOptions()}
                onChange={(weight) => props.onStyle('font-weight', weight)}
              />
            </InspectorField>
            <InspectorField label="Size">
              <InspectorNumberField
                label="Font size"
                icon={<TextT class="size-3" />}
                value={pixels(styles()['font-size'])}
                min={1}
                max={1000}
                unit="px"
                onChange={(size) => props.onStyle('font-size', `${size}px`)}
              />
            </InspectorField>
          </div>
          <InspectorField label="Spacing">
            <div class="grid grid-cols-2 gap-2">
              <InspectorNumberField
                label="Line height"
                icon={<Letter>LH</Letter>}
                value={lineHeightRatio(styles())}
                min={0.5}
                max={5}
                step={0.05}
                onChange={(ratio) =>
                  props.onStyle('line-height', String(ratio))
                }
              />
              <InspectorNumberField
                label="Letter spacing"
                icon={<Letter>LS</Letter>}
                value={pixels(styles()['letter-spacing']) ?? 0}
                min={-50}
                max={100}
                step={0.1}
                unit="px"
                onChange={(spacing) =>
                  props.onStyle('letter-spacing', `${spacing}px`)
                }
              />
            </div>
          </InspectorField>
          <InspectorField label="Color">
            <InspectorColorField
              canvasColors={props.colors}
              label="Text"
              value={colorToHex(styles().color)}
              onChange={(color) => props.onStyle('color', color)}
            />
          </InspectorField>
          <InspectorField label="Align">
            <div class="flex gap-1" role="group" aria-label="Text align">
              <For each={ALIGNMENTS}>
                {(alignment) => (
                  <Button
                    variant={
                      styles()['text-align'] === alignment.value
                        ? 'primary'
                        : 'ghost'
                    }
                    size="icon-xs"
                    aria-label={`Align ${alignment.label.toLowerCase()}`}
                    aria-pressed={styles()['text-align'] === alignment.value}
                    tooltip={alignment.label}
                    onClick={() => props.onStyle('text-align', alignment.value)}
                  >
                    <Dynamic component={alignment.icon} class="size-3.5" />
                  </Button>
                )}
              </For>
            </div>
          </InspectorField>
        </InspectorSection>
      </Show>

      <Show when={props.picked.tag === 'img' && !props.picked.imported}>
        <InspectorSection title="Image">
          <Show when={props.onReplaceImage}>
            {(replace) => (
              <Button size="sm" variant="secondary" onClick={() => replace()()}>
                Replace image
              </Button>
            )}
          </Show>
          <InspectorField label="Description">
            <Input
              size="sm"
              aria-label="Image description"
              value={props.source?.attributes.alt ?? ''}
              onChange={(event) =>
                props.onAttribute('alt', event.currentTarget.value || null)
              }
            />
          </InspectorField>
          <InspectorField label="Fit">
            <InspectorSelect
              label="Image fit"
              value={styles()['object-fit'] ?? written('object-fit') ?? 'fill'}
              options={[
                { value: 'fill', label: 'Stretch' },
                { value: 'cover', label: 'Fill' },
                { value: 'contain', label: 'Fit' },
              ]}
              onChange={(fit) => props.onStyle('object-fit', fit)}
            />
          </InspectorField>
        </InspectorSection>
      </Show>

      <Show when={props.picked.tag === 'a' && !props.picked.imported}>
        <InspectorSection title="Link">
          <InspectorField label="Address">
            <Input
              size="sm"
              aria-label="Link address"
              value={props.source?.attributes.href ?? ''}
              onChange={(event) =>
                props.onAttribute('href', event.currentTarget.value || null)
              }
            />
          </InspectorField>
        </InspectorSection>
      </Show>

      <Show when={!props.picked.imported}>
        <InspectorSection title="Size">
          <SizeField
            label="Width"
            written={written('width')}
            computed={pixels(styles().width)}
            onChange={(value) => props.onStyle('width', value)}
          />
          <SizeField
            label="Height"
            written={written('height')}
            computed={pixels(styles().height)}
            onChange={(value) => props.onStyle('height', value)}
          />
        </InspectorSection>

        <Show when={styles().position === 'absolute'}>
          <InspectorSection title="Position">
            <div class="grid grid-cols-2 gap-2">
              <InspectorNumberField
                label="X"
                icon={<Letter>X</Letter>}
                value={pixels(styles().left)}
                min={-20_000}
                max={20_000}
                unit="px"
                onChange={(x) => props.onStyle('left', `${x}px`)}
              />
              <InspectorNumberField
                label="Y"
                icon={<Letter>Y</Letter>}
                value={pixels(styles().top)}
                min={-20_000}
                max={20_000}
                unit="px"
                onChange={(y) => props.onStyle('top', `${y}px`)}
              />
            </div>
          </InspectorSection>
        </Show>

        <InspectorSection title="Layout">
          <div class="grid grid-cols-2 gap-2">
            <InspectorField label="Padding">
              <InspectorNumberField
                label="Padding"
                icon={<Letter>P</Letter>}
                value={uniformSides(styles(), 'padding')}
                min={0}
                max={2000}
                unit="px"
                onChange={(value) => props.onStyle('padding', `${value}px`)}
              />
            </InspectorField>
            <InspectorField label="Margin">
              <InspectorNumberField
                label="Margin"
                icon={<Letter>M</Letter>}
                value={uniformSides(styles(), 'margin')}
                min={-2000}
                max={2000}
                unit="px"
                onChange={(value) => props.onStyle('margin', `${value}px`)}
              />
            </InspectorField>
          </div>
        </InspectorSection>

        <InspectorSection title="Appearance">
          <InspectorField label="Fill">
            <InspectorColorField
              canvasColors={props.colors}
              label="Fill"
              value={colorToHex(styles()['background-color'])}
              onChange={(color) => props.onStyle('background', color)}
            />
          </InspectorField>
          <div class="grid grid-cols-2 gap-2">
            <InspectorField label="Opacity">
              <InspectorNumberField
                label="Opacity"
                icon={<Letter>%</Letter>}
                value={Math.round(Number(styles().opacity ?? 1) * 100)}
                min={0}
                max={100}
                unit="%"
                onChange={(value) =>
                  props.onStyle(
                    'opacity',
                    value >= 100 ? null : String(value / 100)
                  )
                }
              />
            </InspectorField>
            <InspectorField label="Radius">
              <InspectorNumberField
                label="Corner radius"
                icon={<Letter>R</Letter>}
                value={pixels(styles()['border-top-left-radius'])}
                min={0}
                max={2000}
                unit="px"
                onChange={(value) =>
                  props.onStyle('border-radius', value ? `${value}px` : null)
                }
              />
            </InspectorField>
          </div>
          <InspectorField label="Border">
            <div class="grid grid-cols-[5rem_1fr] gap-2">
              <InspectorNumberField
                label="Border width"
                icon={<Letter>B</Letter>}
                value={
                  styles()['border-top-style'] === 'none'
                    ? 0
                    : pixels(styles()['border-top-width'])
                }
                min={0}
                max={200}
                unit="px"
                onChange={(value) =>
                  props.onStyle(
                    'border',
                    value
                      ? `${value}px solid ${colorToHex(styles()['border-top-color']) ?? 'currentColor'}`
                      : null
                  )
                }
              />
              <InspectorColorField
                canvasColors={props.colors}
                label="Border"
                value={colorToHex(styles()['border-top-color'])}
                onChange={(color) =>
                  props.onStyle(
                    'border',
                    `${Math.max(1, pixels(styles()['border-top-width']) ?? 1)}px solid ${color}`
                  )
                }
              />
            </div>
          </InspectorField>
        </InspectorSection>
      </Show>
    </div>
  );
}

/** The whole source, to edit by hand. */
export function ArtifactSourceField(props: {
  label: string;
  html: string;
  maxLength: number;
  onChange: (html: string) => void;
}): JSX.Element {
  return (
    <InspectorSection title="Advanced">
      <InspectorField label={props.label}>
        <textarea
          class="h-48 w-full resize-y rounded border border-edge-muted bg-panel px-2 py-1 font-mono text-[10px] text-ink outline-none focus:border-edge-focus"
          aria-label={props.label}
          spellcheck={false}
          maxLength={props.maxLength}
          value={props.html}
          onChange={(event) => props.onChange(event.currentTarget.value)}
        />
      </InspectorField>
    </InspectorSection>
  );
}
