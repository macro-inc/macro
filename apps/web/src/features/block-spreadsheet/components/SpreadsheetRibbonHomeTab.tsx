/**
 * The spreadsheet ribbon's Home tab: Clipboard, Font, Alignment, Number and
 * Editing groups shared by the desktop ribbon and phone command sheet.
 */

import {
  ColorBarIcon,
  PopoverItem,
  PopoverLabel,
  PopoverRow,
  PopoverSeparator,
  RibbonButton,
  RibbonGroup,
  RibbonLargeButton,
  RibbonPopover,
  RibbonRow,
  RibbonSplitButton,
  RibbonStack,
  RibbonTextButton,
  useInRibbonSheet,
} from '@core/component/OfficeRibbon/controls';
import type { RibbonTab } from '@core/component/OfficeRibbon/ribbon';
import AlignMiddle from '@icon/system/regular/align-center-vertical-simple.svg';
import ArrowBendDownRight from '@icon/system/regular/arrow-bend-down-right.svg';
import ArrowDown from '@icon/system/regular/arrow-down.svg';
import ArrowRight from '@icon/system/regular/arrow-right.svg';
import Clipboard from '@icon/system/regular/clipboard-text.svg';
import CurrencyDollar from '@icon/system/regular/currency-dollar.svg';
import Eraser from '@icon/system/regular/eraser.svg';
import MagnifyingGlass from '@icon/system/regular/magnifying-glass.svg';
import Minus from '@icon/system/regular/minus.svg';
import PaintBucket from '@icon/system/regular/paint-bucket.svg';
import Percent from '@icon/system/regular/percent.svg';
import Plus from '@icon/system/regular/plus.svg';
import Sigma from '@icon/system/regular/sigma.svg';
import Table from '@icon/system/regular/table.svg';
import TextColor from '@icon/system/regular/text-a-underline.svg';
import TextAlignCenter from '@icon/system/regular/text-align-center.svg';
import TextAlignLeft from '@icon/system/regular/text-align-left.svg';
import TextAlignRight from '@icon/system/regular/text-align-right.svg';
import TextB from '@icon/system/regular/text-b.svg';
import TextIndent from '@icon/system/regular/text-indent.svg';
import TextItalic from '@icon/system/regular/text-italic.svg';
import TextOutdent from '@icon/system/regular/text-outdent.svg';
import TextStrikethrough from '@icon/system/regular/text-strikethrough.svg';
import TextUnderline from '@icon/system/regular/text-underline.svg';
import { Button } from '@ui/components/Button';
import { For, type JSX, Show } from 'solid-js';
import type { SpreadsheetCell } from '../core/spreadsheet-document';
import {
  SPREADSHEET_DATE_FORMATS,
  SPREADSHEET_FUNCTIONS,
  SPREADSHEET_NUMBER_FORMATS,
  type SpreadsheetToolbarProps,
} from '../core/toolbar-types';

const FONT_FAMILIES = [
  { value: 'sans', label: 'Sans serif', font: 'var(--font-sans)' },
  { value: 'serif', label: 'Serif', font: 'Georgia, serif' },
  { value: 'mono', label: 'Monospace', font: 'var(--font-mono)' },
] as const;

// These are document colors, rather than application theme colors.
const CELL_COLORS = [
  { value: '#000000', name: 'Black' },
  { value: '#434343', name: 'Charcoal' },
  { value: '#666666', name: 'Gray' },
  { value: '#b7b7b7', name: 'Light gray' },
  { value: '#d9d9d9', name: 'Silver' },
  { value: '#ffffff', name: 'White' },
  { value: '#ea4335', name: 'Red' },
  { value: '#ff9900', name: 'Orange' },
  { value: '#fbbc04', name: 'Yellow' },
  { value: '#34a853', name: 'Green' },
  { value: '#4285f4', name: 'Blue' },
  { value: '#a142f4', name: 'Purple' },
  { value: '#f4cccc', name: 'Light red' },
  { value: '#fce5cd', name: 'Light orange' },
  { value: '#fff2cc', name: 'Light yellow' },
  { value: '#d9ead3', name: 'Light green' },
  { value: '#cfe2f3', name: 'Light blue' },
  { value: '#d9d2e9', name: 'Light purple' },
] as const;

const MIN_FONT_SIZE = 8;
const MAX_FONT_SIZE = 36;

/**
 * A font size step: a small ribbon button, or in a phone sheet a plain one
 * beside the size (a tile with a caption would split the stepper).
 */
function SizeStep(props: {
  label: string;
  disabled: boolean;
  onClick: () => void;
  children: JSX.Element;
}) {
  return (
    <Show
      when={useInRibbonSheet()}
      fallback={
        <RibbonButton
          aria-label={props.label}
          tooltip={props.label}
          disabled={props.disabled}
          onClick={() => props.onClick()}
        >
          {props.children}
        </RibbonButton>
      }
    >
      <Button
        variant="ghost"
        size="icon-lg"
        class="[&_svg]:size-5"
        aria-label={props.label}
        disabled={props.disabled}
        onClick={() => props.onClick()}
      >
        {props.children}
      </Button>
    </Show>
  );
}

function CellColorMenu(
  props: SpreadsheetToolbarProps & { kind: 'textColor' | 'fillColor' }
) {
  const label = () =>
    props.kind === 'textColor' ? 'Text color' : 'Fill color';
  const current = () => props.cell?.[props.kind] || undefined;
  return (
    <RibbonPopover
      label={label()}
      disabled={props.readonly}
      icon={
        <ColorBarIcon
          icon={props.kind === 'textColor' ? <TextColor /> : <PaintBucket />}
          color={
            current() ??
            (props.kind === 'textColor'
              ? 'var(--color-ink)'
              : 'var(--color-edge)')
          }
        />
      }
    >
      {(close) => (
        <div class="flex flex-col gap-1">
          <PopoverItem
            label={props.kind === 'textColor' ? 'Automatic' : 'No fill'}
            active={!current()}
            onClick={() => {
              close();
              props.onStyle({ [props.kind]: '' });
            }}
          />
          <div class="grid grid-cols-6 gap-1 p-1.5 touch:grid-cols-5">
            <For each={CELL_COLORS}>
              {(color) => (
                <button
                  type="button"
                  role="menuitemradio"
                  aria-checked={current() === color.value}
                  aria-label={`${label()}: ${color.name}`}
                  title={color.name}
                  class="size-6 rounded-sm border border-edge-muted outline-none hover:ring-2 hover:ring-accent focus-visible:ring-2 focus-visible:ring-accent touch:size-[44px]"
                  classList={{
                    'ring-2 ring-accent': current() === color.value,
                  }}
                  style={{ 'background-color': color.value }}
                  onClick={() => {
                    close();
                    props.onStyle({ [props.kind]: color.value });
                  }}
                />
              )}
            </For>
          </div>
        </div>
      )}
    </RibbonPopover>
  );
}

function ToggleButton(props: {
  label: string;
  tooltip?: string;
  on: boolean;
  disabled: boolean;
  onClick: () => void;
  children: JSX.Element;
}) {
  return (
    <RibbonButton
      aria-label={props.label}
      tooltip={props.tooltip ?? props.label}
      aria-pressed={props.on}
      disabled={props.disabled}
      onClick={() => props.onClick()}
    >
      {props.children}
    </RibbonButton>
  );
}

function BorderMenu(props: SpreadsheetToolbarProps) {
  const choices: Array<{ label: string; run: () => void }> = [
    { label: 'All borders', run: () => props.onCommand('border-all') },
    { label: 'Outer borders', run: () => props.onCommand('border-outer') },
    {
      label: 'Bottom border',
      run: () => props.onStyle({ borderBottom: true }),
    },
    { label: 'Top border', run: () => props.onStyle({ borderTop: true }) },
    { label: 'Left border', run: () => props.onStyle({ borderLeft: true }) },
    { label: 'Right border', run: () => props.onStyle({ borderRight: true }) },
    { label: 'Clear borders', run: () => props.onCommand('border-none') },
  ];
  return (
    <RibbonPopover label="Borders" icon={<Table />} disabled={props.readonly}>
      {(close) => (
        <For each={choices}>
          {(choice) => (
            <PopoverItem
              label={choice.label}
              onClick={() => {
                close();
                choice.run();
              }}
            />
          )}
        </For>
      )}
    </RibbonPopover>
  );
}

function FontGroup(props: SpreadsheetToolbarProps) {
  const size = () => props.cell?.fontSize ?? 10;
  const setSize = (value: number) => {
    if (Number.isFinite(value))
      props.onStyle({
        fontSize: Math.max(
          MIN_FONT_SIZE,
          Math.min(MAX_FONT_SIZE, Math.round(value))
        ),
      });
  };
  const cell = () => props.cell;
  const style = (patch: Partial<Omit<SpreadsheetCell, 'value'>>) =>
    props.onStyle(patch);
  return (
    <RibbonGroup label="Font" icon={<TextColor />}>
      <RibbonStack>
        <RibbonRow>
          <RibbonPopover
            label="Font family"
            field="w-28"
            text={
              FONT_FAMILIES.find((font) => font.value === cell()?.fontFamily)
                ?.label ?? 'Sans serif'
            }
            disabled={props.readonly}
          >
            {(close) => (
              <For each={FONT_FAMILIES}>
                {(font) => (
                  <PopoverRow
                    active={(cell()?.fontFamily ?? 'sans') === font.value}
                    onClick={() => {
                      close();
                      style({ fontFamily: font.value });
                    }}
                  >
                    <span style={{ 'font-family': font.font }}>
                      {font.label}
                    </span>
                  </PopoverRow>
                )}
              </For>
            )}
          </RibbonPopover>
          {/* One row in a phone sheet too: − size + reads as a stepper. */}
          <div class="flex items-center gap-0.5">
            <SizeStep
              label="Decrease font size"
              disabled={props.readonly || size() <= MIN_FONT_SIZE}
              onClick={() => setSize(size() - 1)}
            >
              <Minus />
            </SizeStep>
            <input
              aria-label="Font size"
              title="Font size"
              inputmode="numeric"
              type="number"
              min={MIN_FONT_SIZE}
              max={MAX_FONT_SIZE}
              value={size()}
              disabled={props.readonly}
              class="h-7 w-9 appearance-none rounded-md border border-edge-muted bg-input text-center text-ink text-xs outline-none focus:border-accent disabled:opacity-50 touch:h-[44px] touch:w-[44px] touch:text-[max(16px,1rem)] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
              onChange={(event) => {
                setSize(Number(event.currentTarget.value));
                event.currentTarget.value = String(size());
              }}
              onKeyDown={(event) => {
                event.stopPropagation();
                if (event.key === 'Enter') {
                  event.preventDefault();
                  event.currentTarget.blur();
                  props.onRestoreFocus?.();
                }
                if (event.key === 'Escape') {
                  event.preventDefault();
                  event.currentTarget.value = String(size());
                  event.currentTarget.blur();
                  props.onRestoreFocus?.();
                }
              }}
            />
            <SizeStep
              label="Increase font size"
              disabled={props.readonly || size() >= MAX_FONT_SIZE}
              onClick={() => setSize(size() + 1)}
            >
              <Plus />
            </SizeStep>
          </div>
        </RibbonRow>
        <RibbonRow>
          <ToggleButton
            label="Bold"
            tooltip="Bold (⌘/Ctrl B)"
            on={!!cell()?.bold}
            disabled={props.readonly}
            onClick={() => style({ bold: !cell()?.bold })}
          >
            <TextB />
          </ToggleButton>
          <ToggleButton
            label="Italic"
            tooltip="Italic (⌘/Ctrl I)"
            on={!!cell()?.italic}
            disabled={props.readonly}
            onClick={() => style({ italic: !cell()?.italic })}
          >
            <TextItalic />
          </ToggleButton>
          <ToggleButton
            label="Underline"
            tooltip="Underline (⌘/Ctrl U)"
            on={!!cell()?.underline}
            disabled={props.readonly}
            onClick={() => style({ underline: !cell()?.underline })}
          >
            <TextUnderline />
          </ToggleButton>
          <ToggleButton
            label="Strikethrough"
            on={!!cell()?.strikethrough}
            disabled={props.readonly}
            onClick={() => style({ strikethrough: !cell()?.strikethrough })}
          >
            <TextStrikethrough />
          </ToggleButton>
          <BorderMenu {...props} />
          <CellColorMenu {...props} kind="fillColor" />
          <CellColorMenu {...props} kind="textColor" />
        </RibbonRow>
      </RibbonStack>
    </RibbonGroup>
  );
}

function AlignmentGroup(props: SpreadsheetToolbarProps) {
  const horizontal = () => props.cell?.horizontalAlign ?? 'auto';
  return (
    <RibbonGroup label="Alignment" icon={<TextAlignLeft />}>
      <RibbonStack>
        <RibbonRow>
          <RibbonPopover
            label="Horizontal alignment"
            disabled={props.readonly}
            icon={
              horizontal() === 'center' ? (
                <TextAlignCenter />
              ) : horizontal() === 'right' ? (
                <TextAlignRight />
              ) : (
                <TextAlignLeft />
              )
            }
          >
            {(close) => (
              <For each={['auto', 'left', 'center', 'right'] as const}>
                {(align) => (
                  <PopoverItem
                    label={
                      align === 'auto'
                        ? 'Automatic'
                        : align[0].toUpperCase() + align.slice(1)
                    }
                    active={horizontal() === align}
                    onClick={() => {
                      close();
                      props.onStyle({ horizontalAlign: align });
                    }}
                  />
                )}
              </For>
            )}
          </RibbonPopover>
          <RibbonPopover
            label="Vertical alignment"
            disabled={props.readonly}
            icon={<AlignMiddle />}
          >
            {(close) => (
              <For each={['top', 'middle', 'bottom'] as const}>
                {(align) => (
                  <PopoverItem
                    label={align[0].toUpperCase() + align.slice(1)}
                    active={(props.cell?.verticalAlign ?? 'middle') === align}
                    onClick={() => {
                      close();
                      props.onStyle({ verticalAlign: align });
                    }}
                  />
                )}
              </For>
            )}
          </RibbonPopover>
        </RibbonRow>
        <RibbonRow>
          <RibbonButton
            aria-label="Decrease indent"
            tooltip="Decrease indent"
            disabled={props.readonly}
            onClick={() => props.onCommand('indent-decrease')}
          >
            <TextOutdent />
          </RibbonButton>
          <RibbonButton
            aria-label="Increase indent"
            tooltip="Increase indent"
            disabled={props.readonly}
            onClick={() => props.onCommand('indent-increase')}
          >
            <TextIndent />
          </RibbonButton>
        </RibbonRow>
      </RibbonStack>
      <RibbonStack>
        <RibbonTextButton
          aria-label="Wrap text"
          aria-pressed={!!props.cell?.wrap}
          disabled={props.readonly}
          onClick={() => props.onStyle({ wrap: !props.cell?.wrap })}
        >
          <ArrowBendDownRight />
          Wrap Text
        </RibbonTextButton>
      </RibbonStack>
    </RibbonGroup>
  );
}

function NumberGroup(props: SpreadsheetToolbarProps) {
  const decimals = () =>
    props.cell?.decimals != null && props.cell.decimals >= 0
      ? props.cell.decimals
      : 2;
  const format = () => props.cell?.format ?? 'general';
  const formatLabel = () =>
    SPREADSHEET_NUMBER_FORMATS.find((item) => item.value === format())?.label ??
    'Automatic';
  return (
    <RibbonGroup label="Number" icon={<CurrencyDollar />}>
      <RibbonStack>
        <RibbonPopover
          label="Number format"
          field="w-[7.5rem]"
          text={formatLabel()}
          disabled={props.readonly}
        >
          {(close) => (
            <div class="flex max-h-[60vh] min-w-56 flex-col overflow-y-auto">
              <For each={SPREADSHEET_NUMBER_FORMATS}>
                {(item) => (
                  <PopoverItem
                    label={item.label}
                    hint={item.example}
                    active={format() === item.value}
                    onClick={() => {
                      close();
                      props.onStyle({ format: item.value });
                    }}
                  />
                )}
              </For>
              <PopoverSeparator />
              <PopoverLabel>Date formats</PopoverLabel>
              <For each={SPREADSHEET_DATE_FORMATS}>
                {(date) => (
                  <PopoverItem
                    label={date.example}
                    active={
                      format() === 'date' &&
                      props.cell?.numberFormat === date.numberFormat
                    }
                    onClick={() => {
                      close();
                      props.onStyle({
                        format: 'date',
                        numberFormat: date.numberFormat,
                      });
                    }}
                  />
                )}
              </For>
              <PopoverItem
                label="Custom date and time…"
                onClick={() => {
                  close();
                  props.onCommand('custom-date-format');
                }}
              />
            </div>
          )}
        </RibbonPopover>
        <RibbonRow>
          <RibbonButton
            aria-label="Format as currency"
            tooltip="Format as currency"
            disabled={props.readonly}
            onClick={() => props.onStyle({ format: 'currency' })}
          >
            <CurrencyDollar />
          </RibbonButton>
          <RibbonButton
            aria-label="Format as percent"
            tooltip="Format as percent"
            disabled={props.readonly}
            onClick={() => props.onStyle({ format: 'percent' })}
          >
            <Percent />
          </RibbonButton>
          <RibbonButton
            aria-label="Decrease decimal places"
            tooltip="Decrease decimal places"
            class="w-auto px-1"
            disabled={props.readonly || decimals() === 0}
            onClick={() => props.onStyle({ decimals: decimals() - 1 })}
          >
            <span class="font-sans text-[11px] tracking-tight">.0←</span>
          </RibbonButton>
          <RibbonButton
            aria-label="Increase decimal places"
            tooltip="Increase decimal places"
            class="w-auto px-1"
            disabled={props.readonly || decimals() === 10}
            onClick={() => props.onStyle({ decimals: decimals() + 1 })}
          >
            <span class="font-sans text-[11px] tracking-tight">.00→</span>
          </RibbonButton>
        </RibbonRow>
      </RibbonStack>
    </RibbonGroup>
  );
}

function EditingGroup(props: SpreadsheetToolbarProps) {
  return (
    <RibbonGroup label="Editing" icon={<MagnifyingGlass />}>
      <RibbonStack>
        <RibbonPopover
          label="Functions"
          text="AutoSum"
          icon={<Sigma />}
          disabled={props.readonly}
        >
          {(close) => (
            <For each={SPREADSHEET_FUNCTIONS}>
              {(item) => (
                <PopoverItem
                  label={item.name}
                  hint={item.description}
                  onClick={() => {
                    close();
                    props.onCommand(item.command);
                  }}
                />
              )}
            </For>
          )}
        </RibbonPopover>
        <RibbonPopover
          label="Fill"
          text="Fill"
          icon={<ArrowDown />}
          disabled={props.readonly}
        >
          {(close) => (
            <>
              <PopoverItem
                label="Fill down"
                icon={<ArrowDown class="size-4" />}
                onClick={() => {
                  close();
                  props.onCommand('fill-down');
                }}
              />
              <PopoverItem
                label="Fill right"
                icon={<ArrowRight class="size-4" />}
                onClick={() => {
                  close();
                  props.onCommand('fill-right');
                }}
              />
            </>
          )}
        </RibbonPopover>
        <RibbonPopover
          label="Clear"
          text="Clear"
          icon={<Eraser />}
          disabled={props.readonly}
        >
          {(close) => (
            <>
              <PopoverItem
                label="Clear formatting"
                icon={<Eraser class="size-4" />}
                onClick={() => {
                  close();
                  props.onCommand('clear-formatting');
                }}
              />
              <PopoverItem
                label="Clear values"
                onClick={() => {
                  close();
                  props.onCommand('clear-values');
                }}
              />
            </>
          )}
        </RibbonPopover>
      </RibbonStack>
      <RibbonLargeButton
        label="Find"
        aria-label="Find and replace"
        tooltip="Find and replace (⌘/Ctrl F)"
        icon={<MagnifyingGlass />}
        onClick={() => props.onCommand('find')}
      />
    </RibbonGroup>
  );
}

export function homeTab(props: SpreadsheetToolbarProps): RibbonTab {
  return {
    id: 'home',
    label: 'Home',
    content: () => (
      <>
        <RibbonGroup label="Clipboard" icon={<Clipboard />}>
          <RibbonSplitButton
            label="Paste"
            icon={<Clipboard />}
            disabled={props.readonly}
            onClick={() => props.onCommand('paste')}
            menuLabel="Paste special"
          >
            {(close) => (
              <>
                <Show when={!useInRibbonSheet()}>
                  <PopoverItem
                    label="Paste"
                    onClick={() => {
                      close();
                      props.onCommand('paste');
                    }}
                  />
                </Show>
                <PopoverItem
                  label="Paste values only"
                  onClick={() => {
                    close();
                    props.onCommand('paste-values');
                  }}
                />
              </>
            )}
          </RibbonSplitButton>
        </RibbonGroup>
        <FontGroup {...props} />
        <AlignmentGroup {...props} />
        <NumberGroup {...props} />
        <EditingGroup {...props} />
      </>
    ),
  };
}
