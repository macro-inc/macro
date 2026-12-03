import AlignCenter from '@icon/system/regular/text-align-center.svg';
import AlignLeft from '@icon/system/regular/text-align-left.svg';
import AlignRight from '@icon/system/regular/text-align-right.svg';
import Text from '@icon/system/regular/text-t.svg';
import type { TextGeometry } from '@macro-inc/graphics';
import { Button } from '@ui';
import { For, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { TextAlign } from '../core/text-codec';
import type { InspectorNumberScrub } from '../primitives/create-inspector-preview';
import { InspectorField } from './inspector-field';
import { InspectorNumberField } from './inspector-number-field';
import { InspectorSection } from './inspector-section';
import { InspectorSelect } from './inspector-select';

const ALIGNMENTS = [
  { value: 'left', label: 'Left', icon: AlignLeft },
  { value: 'center', label: 'Center', icon: AlignCenter },
  { value: 'right', label: 'Right', icon: AlignRight },
] as const;

export function TextInspector(props: {
  label?: boolean;
  /** How the text is aligned; undefined when its blocks differ. */
  align?: TextAlign;
  /** Align the whole text; absent where it cannot be aligned from here. */
  onAlign?: (align: TextAlign) => void;
  onScrub: () => InspectorNumberScrub;
  geometry: Pick<TextGeometry, 'fontSize' | 'fontFamily'> &
    Partial<Pick<TextGeometry, 'autoWidth'>>;
  onChange: (
    patch: Partial<Pick<TextGeometry, 'fontSize' | 'fontFamily' | 'autoWidth'>>
  ) => void;
}) {
  return (
    <InspectorSection title="Typography">
      <div class="grid grid-cols-2 gap-2">
        <InspectorField label="Font">
          <InspectorSelect
            label="Font family"
            value={props.geometry.fontFamily}
            options={[
              { value: 'sans', label: 'Sans' },
              { value: 'serif', label: 'Serif' },
              { value: 'mono', label: 'Mono' },
            ]}
            onChange={(fontFamily) => props.onChange({ fontFamily })}
          />
        </InspectorField>
        <InspectorField label="Size">
          <InspectorNumberField
            label="Font size"
            icon={<Text class="size-3" />}
            value={Math.round(props.geometry.fontSize * 10) / 10}
            min={4}
            max={512}
            unit="px"
            onChange={(fontSize) => props.onChange({ fontSize })}
            onScrub={props.onScrub}
          />
        </InspectorField>
      </div>
      <Show when={props.onAlign}>
        {(onAlign) => (
          <InspectorField label="Align">
            <div class="flex gap-1" role="group" aria-label="Text align">
              <For each={ALIGNMENTS}>
                {(alignment) => (
                  <Button
                    variant={
                      props.align === alignment.value ? 'primary' : 'ghost'
                    }
                    size="icon-xs"
                    aria-label={`Align text ${alignment.label.toLowerCase()}`}
                    aria-pressed={props.align === alignment.value}
                    tooltip={alignment.label}
                    onClick={() => onAlign()(alignment.value)}
                  >
                    <Dynamic component={alignment.icon} class="size-3.5" />
                  </Button>
                )}
              </For>
            </div>
          </InspectorField>
        )}
      </Show>
      <Show when={!props.label}>
        <button
          type="button"
          aria-pressed={props.geometry.autoWidth}
          class="h-6 w-full rounded-md bg-hover/50 px-2 text-xs outline-none hover:bg-hover focus-visible:ring-2 focus-visible:ring-edge-muted"
          onClick={() =>
            props.onChange({ autoWidth: !props.geometry.autoWidth })
          }
        >
          {props.geometry.autoWidth ? 'Auto width' : 'Wrap to width'}
        </button>
      </Show>
    </InspectorSection>
  );
}
