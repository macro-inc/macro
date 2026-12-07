/**
 * The spreadsheet's ribbon: Excel's Home, Insert, Data and View tabs on the
 * office ribbon the presentation and Word editors share
 * (`@core/component/OfficeRibbon`). Each command is the toolbar's; only the
 * layout is the ribbon's.
 */

import {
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
import {
  OfficeCommandSheet,
  OfficePhoneBar,
  OfficePhoneButton,
} from '@core/component/OfficeRibbon/phone';
import {
  OfficeRibbon,
  type RibbonTab,
} from '@core/component/OfficeRibbon/ribbon';
import { useRibbonTabsOnlyStorage } from '@core/component/OfficeRibbon/tabs-only';
import AlignMiddle from '@icon/system/regular/align-center-vertical-simple.svg';
import ArrowBendDownRight from '@icon/system/regular/arrow-bend-down-right.svg';
import ArrowClockwise from '@icon/system/regular/arrow-clockwise.svg';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ArrowDown from '@icon/system/regular/arrow-down.svg';
import ArrowRight from '@icon/system/regular/arrow-right.svg';
import CaretCircleDown from '@icon/system/regular/caret-circle-down.svg';
import ChartBar from '@icon/system/regular/chart-bar.svg';
import CommentIcon from '@icon/system/regular/chat-circle.svg';
import CheckSquare from '@icon/system/regular/check-square.svg';
import Clipboard from '@icon/system/regular/clipboard-text.svg';
import Crosshair from '@icon/system/regular/crosshair.svg';
import CurrencyDollar from '@icon/system/regular/currency-dollar.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import Eraser from '@icon/system/regular/eraser.svg';
import FunctionIcon from '@icon/system/regular/function.svg';
import GridFour from '@icon/system/regular/grid-four.svg';
import ImageIcon from '@icon/system/regular/image.svg';
import MagnifyingGlass from '@icon/system/regular/magnifying-glass.svg';
import MagnifyingGlassPlus from '@icon/system/regular/magnifying-glass-plus.svg';
import Minus from '@icon/system/regular/minus.svg';
import PaintBucket from '@icon/system/regular/paint-bucket.svg';
import Percent from '@icon/system/regular/percent.svg';
import Plus from '@icon/system/regular/plus.svg';
import Selection from '@icon/system/regular/selection.svg';
import Sigma from '@icon/system/regular/sigma.svg';
import SortAscending from '@icon/system/regular/sort-ascending.svg';
import SortDescending from '@icon/system/regular/sort-descending.svg';
import Table from '@icon/system/regular/table.svg';
import TextColor from '@icon/system/regular/text-a-underline.svg';
import TextAa from '@icon/system/regular/text-aa.svg';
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
import { createSignal, For, type JSX, mergeProps, Show } from 'solid-js';
import { CHART_TYPES } from '../core/chart-builder';
import type { SpreadsheetCell } from '../core/spreadsheet-document';
import {
  SPREADSHEET_DATE_FORMATS,
  SPREADSHEET_FUNCTIONS,
  SPREADSHEET_NUMBER_FORMATS,
  SPREADSHEET_ZOOM_LEVELS,
  type SpreadsheetCommand,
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

/**
 * The editor holds some commands (a dialog, a table, checkboxes) until a
 * closing menu gives focus back. A plain button closes no menu, so it gives
 * focus back itself, which runs them.
 */
function runDeferred(
  props: SpreadsheetToolbarProps,
  command: SpreadsheetCommand
) {
  props.onCommand(command);
  props.onRestoreFocus?.();
}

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
        aria-label={props.label}
        disabled={props.disabled}
        onClick={() => props.onClick()}
      >
        {props.children}
      </Button>
    </Show>
  );
}

const MIN_FONT_SIZE = 8;
const MAX_FONT_SIZE = 36;

/** A colored bar under an icon showing the cell's color. */
function ColorBar(props: { icon: JSX.Element; color: string }) {
  return (
    <span class="relative flex flex-col items-center">
      {props.icon}
      <span
        class="-mt-0.5 h-[3px] w-3.5 rounded-sm"
        style={{ background: props.color }}
      />
    </span>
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
        <ColorBar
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
          <div class="grid grid-cols-6 gap-1 p-1.5">
            <For each={CELL_COLORS}>
              {(color) => (
                <button
                  type="button"
                  role="menuitemradio"
                  aria-checked={current() === color.value}
                  aria-label={`${label()}: ${color.name}`}
                  title={color.name}
                  class="size-6 rounded-sm border border-edge-muted outline-none hover:ring-2 hover:ring-accent focus-visible:ring-2 focus-visible:ring-accent"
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
              class="h-7 w-9 appearance-none rounded-md border border-edge-muted bg-input text-center text-ink text-xs outline-none focus:border-accent disabled:opacity-50 [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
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

function homeTab(props: SpreadsheetToolbarProps): RibbonTab {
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
                <PopoverItem
                  label="Paste"
                  onClick={() => {
                    close();
                    props.onCommand('paste');
                  }}
                />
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

function insertTab(props: SpreadsheetToolbarProps): RibbonTab {
  const charts = (more: boolean) =>
    CHART_TYPES.filter(
      (type) => 'more' in type === more && !('catalog' in type)
    );
  const canInsert = () => !props.readonly && !!props.onInsertChart;
  return {
    id: 'insert',
    label: 'Insert',
    content: () => (
      <>
        <RibbonGroup label="Tables" icon={<Table />}>
          <RibbonLargeButton
            label={props.inTable ? 'Table options' : 'Table'}
            aria-label={props.inTable ? 'Table options' : 'Convert to table'}
            icon={<Table />}
            disabled={props.readonly}
            onClick={() => runDeferred(props, 'table')}
          />
        </RibbonGroup>
        <RibbonGroup label="Charts" icon={<ChartBar />}>
          <RibbonPopover
            label="Insert chart"
            text="Chart"
            icon={<ChartBar />}
            large
            disabled={!canInsert()}
          >
            {(close) => (
              <>
                <PopoverLabel>Chart of the selected cells</PopoverLabel>
                <For each={charts(false)}>
                  {(type) => (
                    <PopoverItem
                      label={type.label}
                      onClick={() => {
                        close();
                        props.onInsertChart?.(type.id);
                      }}
                    />
                  )}
                </For>
              </>
            )}
          </RibbonPopover>
          <RibbonPopover
            label="More charts"
            text="More charts"
            icon={<ChartBar />}
            large
            disabled={!canInsert()}
          >
            {(close) => (
              <div class="flex max-h-[60vh] flex-col overflow-y-auto">
                <For each={charts(true)}>
                  {(type) => (
                    <PopoverItem
                      label={type.label}
                      onClick={() => {
                        close();
                        props.onInsertChart?.(type.id);
                      }}
                    />
                  )}
                </For>
              </div>
            )}
          </RibbonPopover>
        </RibbonGroup>
        <RibbonGroup label="Illustrations" icon={<ImageIcon />}>
          <RibbonLargeButton
            label="Image"
            aria-label="Image…"
            icon={<ImageIcon />}
            disabled={!canInsert()}
            onClick={() => props.onInsertImage?.()}
          />
          <Show when={props.onSelectDrawings}>
            {(select) => (
              <RibbonLargeButton
                label="Select charts and images"
                tooltip="Select charts and images (Ctrl Alt 5)"
                icon={<Selection />}
                disabled={props.readonly}
                onClick={() => select()()}
              />
            )}
          </Show>
        </RibbonGroup>
        <RibbonGroup label="Controls" icon={<CheckSquare />}>
          <RibbonStack>
            <RibbonTextButton
              aria-label="Checkbox"
              disabled={props.readonly}
              onClick={() => runDeferred(props, 'insert-checkbox')}
            >
              <CheckSquare />
              Checkbox
            </RibbonTextButton>
          </RibbonStack>
        </RibbonGroup>
        <CommentsGroup {...props} />
      </>
    ),
  };
}

function dataTab(props: SpreadsheetToolbarProps): RibbonTab {
  return {
    id: 'data',
    label: 'Data',
    content: () => (
      <>
        <RibbonGroup label="Sort" icon={<SortAscending />}>
          <RibbonStack>
            <RibbonTextButton
              aria-label="Sort selected range A → Z"
              disabled={props.readonly}
              onClick={() => props.onCommand('sort-asc')}
            >
              <SortAscending />
              Sort A to Z
            </RibbonTextButton>
            <RibbonTextButton
              aria-label="Sort selected range Z → A"
              disabled={props.readonly}
              onClick={() => props.onCommand('sort-desc')}
            >
              <SortDescending />
              Sort Z to A
            </RibbonTextButton>
          </RibbonStack>
        </RibbonGroup>
        <RibbonGroup label="Data Tools" icon={<FunctionIcon />}>
          <RibbonStack>
            <RibbonTextButton
              aria-label="Trim whitespace"
              disabled={props.readonly}
              onClick={() => props.onCommand('trim-whitespace')}
            >
              <TextAlignLeft />
              Trim Whitespace
            </RibbonTextButton>
            <RibbonTextButton
              aria-label="Dropdown…"
              disabled={props.readonly}
              onClick={() => runDeferred(props, 'dropdown')}
            >
              <CaretCircleDown />
              Dropdown
            </RibbonTextButton>
          </RibbonStack>
        </RibbonGroup>
        <RibbonGroup label="Forecast" icon={<Crosshair />}>
          <RibbonLargeButton
            label="Goal Seek"
            aria-label="Goal Seek…"
            icon={<Crosshair />}
            disabled={props.readonly}
            onClick={() => props.onCommand('goal-seek')}
          />
        </RibbonGroup>
      </>
    ),
  };
}

function CommentsGroup(props: SpreadsheetToolbarProps) {
  return (
    <Show when={props.onComment}>
      <RibbonGroup label="Comments" icon={<CommentIcon />}>
        <RibbonLargeButton
          label="New Comment"
          aria-label="Comment"
          tooltip="Comment on selected cells (⌘/Ctrl Alt M)"
          icon={<CommentIcon />}
          disabled={!props.canComment}
          onClick={() => props.onComment?.()}
        />
      </RibbonGroup>
    </Show>
  );
}

function reviewTab(props: SpreadsheetToolbarProps): RibbonTab {
  return {
    id: 'review',
    label: 'Review',
    content: () => <CommentsGroup {...props} />,
  };
}

function viewTab(props: SpreadsheetToolbarProps): RibbonTab {
  return {
    id: 'view',
    label: 'View',
    content: () => (
      <>
        <RibbonGroup label="Zoom" icon={<MagnifyingGlassPlus />}>
          <RibbonPopover
            label="Zoom"
            text={`${props.zoom}%`}
            icon={<MagnifyingGlassPlus />}
            large
          >
            {(close) => (
              <For each={SPREADSHEET_ZOOM_LEVELS}>
                {(zoom) => (
                  <PopoverItem
                    label={`${zoom}%`}
                    active={props.zoom === zoom}
                    onClick={() => {
                      close();
                      props.onZoom(zoom);
                    }}
                  />
                )}
              </For>
            )}
          </RibbonPopover>
        </RibbonGroup>
        <RibbonGroup label="Show" icon={<GridFour />}>
          <RibbonStack>
            <RibbonTextButton
              aria-label="Gridlines"
              aria-pressed={props.showGridlines}
              disabled={props.readonly}
              onClick={() => props.onCommand('toggle-gridlines')}
            >
              <GridFour />
              Gridlines
            </RibbonTextButton>
            <RibbonTextButton
              aria-label="Formula bar"
              aria-pressed={props.showFormulaBar}
              onClick={() => props.onCommand('toggle-formula-bar')}
            >
              <FunctionIcon />
              Formula Bar
            </RibbonTextButton>
            <RibbonTextButton
              aria-label="Formulas"
              aria-pressed={props.showFormulas}
              onClick={() => props.onCommand('toggle-formulas')}
            >
              <Sigma />
              Formulas
            </RibbonTextButton>
          </RibbonStack>
        </RibbonGroup>
      </>
    ),
  };
}

/** The spreadsheet's tabs, for the ribbon and the phone's command sheet. */
export function spreadsheetRibbonTabs(
  props: SpreadsheetToolbarProps
): RibbonTab[] {
  return [
    homeTab(props),
    insertTab(props),
    dataTab(props),
    ...(props.onComment ? [reviewTab(props)] : []),
    viewTab(props),
  ];
}

export function SpreadsheetRibbon(props: SpreadsheetToolbarProps) {
  // The ribbon keeps focus where it was, so a command that ends a cell edit
  // would leave the keyboard nowhere: give it back to the grid, except after
  // a command that opens something to type in.
  const ribbonProps = mergeProps(props, {
    onCommand: (command: SpreadsheetCommand) => {
      props.onCommand(command);
      if (!SHEET_CLOSING_COMMANDS.has(command)) props.onRestoreFocus?.();
    },
  });
  return (
    <OfficeRibbon
      tabs={spreadsheetRibbonTabs(ribbonProps)}
      testIdPrefix="spreadsheet"
      tabsOnlyStorage={useRibbonTabsOnlyStorage('spreadsheet')}
      keepFocus
      refocus={() => props.onRestoreFocus?.()}
      start={
        <>
          <RibbonButton
            aria-label="Undo"
            tooltip="Undo (⌘/Ctrl Z)"
            disabled={props.readonly || !props.canUndo}
            onClick={() => props.onCommand('undo')}
          >
            <ArrowCounterClockwise />
          </RibbonButton>
          <RibbonButton
            aria-label="Redo"
            tooltip="Redo (⌘/Ctrl Shift Z)"
            disabled={props.readonly || !props.canRedo}
            onClick={() => props.onCommand('redo')}
          >
            <ArrowClockwise />
          </RibbonButton>
          <div class="mx-1 h-4 w-px bg-edge-muted" />
        </>
      }
      end={
        <div class="flex items-center gap-1">
          <Show when={props.readonly}>
            <span class="px-2 text-ink-muted text-xs">View only</span>
          </Show>
        </div>
      }
    />
  );
}

/** Commands that open something to type or answer in: a dialog, the find
 * bar, the cell editor with a function. */
const SHEET_CLOSING_COMMANDS = new Set<SpreadsheetCommand>([
  'table',
  'dropdown',
  'goal-seek',
  'find',
  'custom-date-format',
  ...SPREADSHEET_FUNCTIONS.map((item) => item.command),
]);

/**
 * The spreadsheet's commands on a phone: Undo and Redo, and buttons that open
 * the ribbon's tabs as a sheet of tiles (`OfficeCommandSheet`), as Excel for
 * iPhone does. Shown under the sheet tabs in place of the ribbon.
 */
export function SpreadsheetPhoneBar(props: SpreadsheetToolbarProps) {
  const [tab, setTab] = createSignal('home');
  const [open, setOpen] = createSignal(false);
  const show = (id: string) => {
    setTab(id);
    setOpen(true);
  };
  const sheetProps = mergeProps(props, {
    onCommand: (command: SpreadsheetCommand) => {
      // Otherwise the first tap in what the command opened only dismisses
      // the sheet, and takes a dialog down with it.
      if (SHEET_CLOSING_COMMANDS.has(command)) setOpen(false);
      props.onCommand(command);
      // The sheet's menus have no ribbon to give focus back as they close,
      // which runs the commands the editor holds until then.
      props.onRestoreFocus?.();
    },
    // These open a file picker or select on the sheet behind: close first.
    get onInsertImage() {
      const insert = props.onInsertImage;
      return (
        insert &&
        (() => {
          setOpen(false);
          insert();
        })
      );
    },
    get onSelectDrawings() {
      const select = props.onSelectDrawings;
      return (
        select &&
        (() => {
          setOpen(false);
          select();
        })
      );
    },
  });
  return (
    <>
      <OfficePhoneBar keepFocus testId="spreadsheet-phone-toolbar">
        <OfficePhoneButton
          label="Undo"
          icon={<ArrowCounterClockwise class="size-6 shrink-0" />}
          disabled={props.readonly || !props.canUndo}
          onClick={() => props.onCommand('undo')}
        />
        <OfficePhoneButton
          label="Redo"
          icon={<ArrowClockwise class="size-6 shrink-0" />}
          disabled={props.readonly || !props.canRedo}
          onClick={() => props.onCommand('redo')}
        />
        <OfficePhoneButton
          label="Format"
          icon={<TextAa class="size-6 shrink-0" />}
          data-testid="spreadsheet-phone-format"
          aria-haspopup="dialog"
          onClick={() => show('home')}
        />
        <OfficePhoneButton
          label="Insert"
          icon={<Plus class="size-6 shrink-0" />}
          data-testid="spreadsheet-phone-insert"
          aria-haspopup="dialog"
          onClick={() => show('insert')}
        />
        <Show when={props.onComment}>
          <OfficePhoneButton
            label="Comment"
            icon={<CommentIcon class="size-6 shrink-0" />}
            disabled={!props.canComment}
            onClick={() => props.onComment?.()}
          />
        </Show>
        <OfficePhoneButton
          label="More commands"
          icon={<DotsThree class="size-6 shrink-0" />}
          data-testid="spreadsheet-phone-more"
          aria-haspopup="dialog"
          onClick={() => show(tab())}
        />
      </OfficePhoneBar>
      <Show when={open()}>
        <OfficeCommandSheet
          tabs={spreadsheetRibbonTabs(sheetProps)}
          activeTab={tab()}
          onTabChange={setTab}
          keepFocus
          testId="spreadsheet-phone-ribbon"
          onClose={() => setOpen(false)}
        />
      </Show>
    </>
  );
}
