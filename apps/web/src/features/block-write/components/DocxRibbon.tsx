/**
 * The Word editor's ribbon: Word's Home, Insert and Review tabs, and a Table
 * tab while the caret is in a table, on the office ribbon the presentation
 * and spreadsheet editors share (`@core/component/OfficeRibbon`).
 */

import {
  PopoverItem,
  PopoverRow,
  PopoverSeparator,
  RibbonButton,
  RibbonGroup,
  RibbonLargeButton,
  RibbonPopover,
  RibbonRow,
  RibbonStack,
  RibbonTextButton,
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
import ArrowClockwise from '@icon/system/regular/arrow-clockwise.svg';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ArrowsDownUp from '@icon/system/regular/arrows-down-up.svg';
import AsteriskSimple from '@icon/system/regular/asterisk-simple.svg';
import ChatCircleText from '@icon/system/regular/chat-circle-text.svg';
import Check from '@icon/system/regular/check.svg';
import ColumnsPlusLeft from '@icon/system/regular/columns-plus-left.svg';
import ColumnsPlusRight from '@icon/system/regular/columns-plus-right.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import Eye from '@icon/system/regular/eye.svg';
import EyeSlash from '@icon/system/regular/eye-slash.svg';
import GitDiff from '@icon/system/regular/git-diff.svg';
import Highlighter from '@icon/system/regular/highlighter.svg';
import ListBullets from '@icon/system/regular/list-bullets.svg';
import ListNumbers from '@icon/system/regular/list-numbers.svg';
import MagnifyingGlass from '@icon/system/regular/magnifying-glass.svg';
import Note from '@icon/system/regular/note.svg';
import Plus from '@icon/system/regular/plus.svg';
import RowsPlusBottom from '@icon/system/regular/rows-plus-bottom.svg';
import RowsPlusTop from '@icon/system/regular/rows-plus-top.svg';
import Table from '@icon/system/regular/table.svg';
import TextAUnderline from '@icon/system/regular/text-a-underline.svg';
import TextAa from '@icon/system/regular/text-aa.svg';
import TextAlignCenter from '@icon/system/regular/text-align-center.svg';
import TextAlignJustify from '@icon/system/regular/text-align-justify.svg';
import TextAlignLeft from '@icon/system/regular/text-align-left.svg';
import TextAlignRight from '@icon/system/regular/text-align-right.svg';
import TextB from '@icon/system/regular/text-b.svg';
import TextIndent from '@icon/system/regular/text-indent.svg';
import TextItalic from '@icon/system/regular/text-italic.svg';
import TextOutdent from '@icon/system/regular/text-outdent.svg';
import TextStrikethrough from '@icon/system/regular/text-strikethrough.svg';
import TextSubscript from '@icon/system/regular/text-subscript.svg';
import TextSuperscript from '@icon/system/regular/text-superscript.svg';
import TextTSlash from '@icon/system/regular/text-t-slash.svg';
import TextUnderline from '@icon/system/regular/text-underline.svg';
import Trash from '@icon/system/regular/trash.svg';
import X from '@icon/system/regular/x.svg';
import { createSignal, For, type JSX, mergeProps, Show } from 'solid-js';

export type DocxInlineFormat =
  | 'bold'
  | 'italic'
  | 'underline'
  | 'strike'
  | 'superscript'
  | 'subscript';
/** Table row and column commands. */
export type DocxTableOp =
  | 'rowAbove'
  | 'rowBelow'
  | 'columnLeft'
  | 'columnRight'
  | 'deleteRow'
  | 'deleteColumn'
  | 'deleteTable';
export type DocxAlignment = 'left' | 'center' | 'right' | 'justify';
export type DocxParagraphStyle = { id: string; name: string };

/** Font sizes offered in the size picker (points). */
const FONT_SIZES = [8, 9, 10, 10.5, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72];

/** Font families offered in the font picker. */
const FONT_FAMILIES = [
  'Arial',
  'Calibri',
  'Cambria',
  'Courier New',
  'Garamond',
  'Georgia',
  'Segoe UI',
  'Tahoma',
  'Times New Roman',
  'Verdana',
];

/** Word's standard text colors (`RRGGBB`). */
const TEXT_COLORS: Array<{ name: string; hex: string }> = [
  { name: 'Black', hex: '000000' },
  { name: 'Dark red', hex: 'C00000' },
  { name: 'Red', hex: 'FF0000' },
  { name: 'Orange', hex: 'FFC000' },
  { name: 'Yellow', hex: 'FFFF00' },
  { name: 'Light green', hex: '92D050' },
  { name: 'Green', hex: '00B050' },
  { name: 'Light blue', hex: '00B0F0' },
  { name: 'Blue', hex: '0070C0' },
  { name: 'Dark blue', hex: '002060' },
  { name: 'Purple', hex: '7030A0' },
];

/** Word's highlight colors: name in the file, label, swatch. */
const HIGHLIGHTS: Array<{ value: string; name: string; hex: string }> = [
  { value: 'yellow', name: 'Yellow', hex: 'FFFF00' },
  { value: 'green', name: 'Bright green', hex: '00FF00' },
  { value: 'cyan', name: 'Turquoise', hex: '00FFFF' },
  { value: 'magenta', name: 'Pink', hex: 'FF00FF' },
  { value: 'blue', name: 'Blue', hex: '0000FF' },
  { value: 'red', name: 'Red', hex: 'FF0000' },
  { value: 'darkBlue', name: 'Dark blue', hex: '000080' },
  { value: 'darkCyan', name: 'Teal', hex: '008080' },
  { value: 'darkGreen', name: 'Green', hex: '008000' },
  { value: 'darkMagenta', name: 'Violet', hex: '800080' },
  { value: 'darkRed', name: 'Dark red', hex: '800000' },
  { value: 'darkYellow', name: 'Dark yellow', hex: '808000' },
  { value: 'darkGray', name: 'Gray 50%', hex: '808080' },
  { value: 'lightGray', name: 'Gray 25%', hex: 'C0C0C0' },
];

/** Line spacing multiples offered. */
const LINE_SPACINGS = [1, 1.15, 1.5, 2, 2.5, 3];

const TABLE_OPS: Array<{ op: DocxTableOp; label: string }> = [
  { op: 'rowAbove', label: 'Insert row above' },
  { op: 'rowBelow', label: 'Insert row below' },
  { op: 'columnLeft', label: 'Insert column left' },
  { op: 'columnRight', label: 'Insert column right' },
  { op: 'deleteRow', label: 'Delete row' },
  { op: 'deleteColumn', label: 'Delete column' },
  { op: 'deleteTable', label: 'Delete table' },
];

export type DocxRibbonProps = {
  canEdit: boolean;
  canComment: boolean;
  format: Partial<Record<DocxInlineFormat, boolean>>;
  /** Font size at the selection (points). */
  fontSize: number | null;
  /** Font family at the selection. */
  fontFamily: string | null;
  /** Text color at the selection (`RRGGBB`, null for automatic). */
  color: string | null;
  /** Highlight at the selection (a Word highlight name). */
  highlight: string | null;
  /** Line spacing of the paragraph as a multiple, when it is one. */
  lineSpacing: number | null;
  /** The caret is in a table. */
  inTable: boolean;
  paragraphStyle: string | null;
  paragraphStyles: DocxParagraphStyle[];
  /** Tracked changes shown inline (else the document as if accepted). */
  showMarkup: boolean;
  /** The document records everyone's edits as tracked changes. */
  tracking: boolean;
  /** The selection (or the caret) is on a tracked change. */
  onRevision: boolean;
  onFormat: (format: DocxInlineFormat) => void;
  onFontSize: (size: number) => void;
  onFontFamily: (family: string) => void;
  /** Set the text color (`RRGGBB`), or null for automatic. */
  onColor: (color: string | null) => void;
  /** Set the highlight (a Word highlight name), or null to remove it. */
  onHighlight: (highlight: string | null) => void;
  onClearFormat: () => void;
  /** Indent (or outdent) the paragraphs. */
  onIndent: (forward: boolean) => void;
  onLineSpacing: (multiple: number) => void;
  onTable: (op: DocxTableOp) => void;
  /** Put focus back in the document (after a menu closes). */
  onRefocus?: () => void;
  onParagraphStyle: (styleId: string) => void;
  onList: (kind: 'bullet' | 'number') => void;
  onAlign: (alignment: DocxAlignment) => void;
  onUndo: () => void;
  onRedo: () => void;
  onInsertTable: () => void;
  /** Insert a footnote (or endnote) at the caret. */
  onInsertNote: (endnote: boolean) => void;
  /** The selection is in the body (notes are inserted from there). */
  inBody: boolean;
  onToggleMarkup: () => void;
  onToggleTracking: () => void;
  /** Accept the change at the selection, or every change. */
  onAccept: (all: boolean) => void;
  /** Reject the change at the selection, or every change. */
  onReject: (all: boolean) => void;
  onComment: () => void;
  /** Open find (and replace). */
  onFind: () => void;
};

const INLINE: Array<{
  format: DocxInlineFormat;
  label: string;
  icon: () => JSX.Element;
  shortcut?: string;
}> = [
  {
    format: 'bold',
    label: 'Bold',
    icon: () => <TextB />,
    shortcut: 'Mod+B',
  },
  {
    format: 'italic',
    label: 'Italic',
    icon: () => <TextItalic />,
    shortcut: 'Mod+I',
  },
  {
    format: 'underline',
    label: 'Underline',
    icon: () => <TextUnderline />,
    shortcut: 'Mod+U',
  },
  {
    format: 'strike',
    label: 'Strikethrough',
    icon: () => <TextStrikethrough />,
  },
  {
    format: 'superscript',
    label: 'Superscript',
    icon: () => <TextSuperscript />,
    shortcut: 'Mod+Shift+=',
  },
  {
    format: 'subscript',
    label: 'Subscript',
    icon: () => <TextSubscript />,
    shortcut: 'Mod+=',
  },
];

const ALIGNMENTS: Array<{
  alignment: DocxAlignment;
  label: string;
  icon: () => JSX.Element;
}> = [
  { alignment: 'left', label: 'Align left', icon: () => <TextAlignLeft /> },
  {
    alignment: 'center',
    label: 'Align center',
    icon: () => <TextAlignCenter />,
  },
  { alignment: 'right', label: 'Align right', icon: () => <TextAlignRight /> },
  { alignment: 'justify', label: 'Justify', icon: () => <TextAlignJustify /> },
];

/** A square of a document color. */
function Swatch(props: { hex: string | null }) {
  return (
    <span
      class="inline-block size-3.5 shrink-0 rounded-[3px] border border-edge-muted"
      style={{ background: props.hex ? `#${props.hex}` : 'transparent' }}
    />
  );
}

/** A colored bar under an icon showing the current color. */
function ColorBar(props: { icon: JSX.Element; hex: string | null }) {
  return (
    <span class="flex flex-col items-center">
      {props.icon}
      <span
        class="-mt-0.5 h-[3px] w-3.5 rounded-sm"
        style={{ background: props.hex ? `#${props.hex}` : 'currentColor' }}
      />
    </span>
  );
}

/** Writes a size the way Word shows it (10.5, not 10.50). */
const sizeLabel = (size: number | null) => (size === null ? '' : String(size));

function FontGroup(props: DocxRibbonProps) {
  const ro = () => !props.canEdit;
  return (
    <RibbonGroup label="Font" icon={<TextAa />}>
      <RibbonStack>
        <RibbonRow>
          <RibbonPopover
            label="Font"
            field="w-32"
            text={props.fontFamily ?? ''}
            testId="docx-menu-font"
            disabled={ro()}
          >
            {(close) => (
              <div class="flex max-h-[60vh] flex-col overflow-y-auto">
                <For each={FONT_FAMILIES}>
                  {(family) => (
                    <PopoverRow
                      active={family === props.fontFamily}
                      onClick={() => {
                        close();
                        props.onFontFamily(family);
                      }}
                    >
                      <span style={{ 'font-family': `"${family}"` }}>
                        {family}
                      </span>
                    </PopoverRow>
                  )}
                </For>
              </div>
            )}
          </RibbonPopover>
          <RibbonPopover
            label="Font size"
            field="w-14"
            text={sizeLabel(props.fontSize)}
            testId="docx-menu-size"
            disabled={ro()}
          >
            {(close) => (
              <div class="flex max-h-[60vh] flex-col overflow-y-auto">
                <For each={FONT_SIZES}>
                  {(size) => (
                    <PopoverItem
                      label={String(size)}
                      active={size === props.fontSize}
                      onClick={() => {
                        close();
                        props.onFontSize(size);
                      }}
                    />
                  )}
                </For>
              </div>
            )}
          </RibbonPopover>
        </RibbonRow>
        <RibbonRow>
          <For each={INLINE}>
            {(item) => (
              <RibbonButton
                aria-label={item.label}
                tooltip={{ content: item.label, shortcut: item.shortcut }}
                aria-pressed={!!props.format[item.format]}
                disabled={ro()}
                onClick={() => props.onFormat(item.format)}
              >
                {item.icon()}
              </RibbonButton>
            )}
          </For>
          <RibbonPopover
            label="Highlight"
            icon={<ColorBar icon={<Highlighter />} hex={highlightHex(props)} />}
            testId="docx-menu-highlight"
            disabled={ro()}
          >
            {(close) => (
              <>
                <PopoverRow
                  active={props.highlight === null}
                  onClick={() => {
                    close();
                    props.onHighlight(null);
                  }}
                >
                  <Swatch hex={null} />
                  <span>No highlight</span>
                </PopoverRow>
                <For each={HIGHLIGHTS}>
                  {(h) => (
                    <PopoverRow
                      active={props.highlight === h.value}
                      onClick={() => {
                        close();
                        props.onHighlight(h.value);
                      }}
                    >
                      <Swatch hex={h.hex} />
                      <span>{h.name}</span>
                    </PopoverRow>
                  )}
                </For>
              </>
            )}
          </RibbonPopover>
          <RibbonPopover
            label="Text color"
            icon={<ColorBar icon={<TextAUnderline />} hex={props.color} />}
            testId="docx-menu-color"
            disabled={ro()}
          >
            {(close) => (
              <>
                <PopoverRow
                  active={props.color === null}
                  onClick={() => {
                    close();
                    props.onColor(null);
                  }}
                >
                  <Swatch hex={null} />
                  <span>Automatic</span>
                </PopoverRow>
                <For each={TEXT_COLORS}>
                  {(c) => (
                    <PopoverRow
                      active={props.color === c.hex}
                      onClick={() => {
                        close();
                        props.onColor(c.hex);
                      }}
                    >
                      <Swatch hex={c.hex} />
                      <span>{c.name}</span>
                    </PopoverRow>
                  )}
                </For>
              </>
            )}
          </RibbonPopover>
          <RibbonButton
            aria-label="Clear formatting"
            tooltip="Clear formatting"
            disabled={ro()}
            onClick={() => props.onClearFormat()}
          >
            <TextTSlash />
          </RibbonButton>
        </RibbonRow>
      </RibbonStack>
    </RibbonGroup>
  );
}

function highlightHex(props: DocxRibbonProps): string | null {
  return HIGHLIGHTS.find((h) => h.value === props.highlight)?.hex ?? null;
}

function ParagraphGroup(props: DocxRibbonProps) {
  const ro = () => !props.canEdit;
  return (
    <RibbonGroup label="Paragraph" icon={<TextAlignLeft />}>
      <RibbonStack>
        <RibbonRow>
          <RibbonButton
            aria-label="Bulleted list"
            tooltip="Bulleted list"
            disabled={ro()}
            onClick={() => props.onList('bullet')}
          >
            <ListBullets />
          </RibbonButton>
          <RibbonButton
            aria-label="Numbered list"
            tooltip="Numbered list"
            disabled={ro()}
            onClick={() => props.onList('number')}
          >
            <ListNumbers />
          </RibbonButton>
          <RibbonButton
            aria-label="Decrease indent"
            tooltip={{ content: 'Decrease indent', shortcut: 'Shift+Tab' }}
            disabled={ro()}
            onClick={() => props.onIndent(false)}
          >
            <TextOutdent />
          </RibbonButton>
          <RibbonButton
            aria-label="Increase indent"
            tooltip="Increase indent"
            disabled={ro()}
            onClick={() => props.onIndent(true)}
          >
            <TextIndent />
          </RibbonButton>
        </RibbonRow>
        <RibbonRow>
          <For each={ALIGNMENTS}>
            {(item) => (
              <RibbonButton
                aria-label={item.label}
                tooltip={item.label}
                disabled={ro()}
                onClick={() => props.onAlign(item.alignment)}
              >
                {item.icon()}
              </RibbonButton>
            )}
          </For>
          <RibbonPopover
            label="Line spacing"
            icon={<ArrowsDownUp />}
            testId="docx-menu-line-spacing"
            disabled={ro()}
          >
            {(close) => (
              <For each={LINE_SPACINGS}>
                {(m) => (
                  <PopoverItem
                    label={m.toFixed(m === 1.15 ? 2 : 1)}
                    active={
                      props.lineSpacing !== null &&
                      Math.abs(props.lineSpacing - m) < 0.01
                    }
                    onClick={() => {
                      close();
                      props.onLineSpacing(m);
                    }}
                  />
                )}
              </For>
            )}
          </RibbonPopover>
        </RibbonRow>
      </RibbonStack>
    </RibbonGroup>
  );
}

function StylesGroup(props: DocxRibbonProps) {
  const current = () =>
    props.paragraphStyles.find((style) => style.id === props.paragraphStyle)
      ?.name ?? (props.paragraphStyle ? 'Custom style' : 'Style');
  return (
    <RibbonGroup label="Styles" icon={<TextAa />}>
      <RibbonPopover
        label="Paragraph style"
        field="w-36"
        text={current()}
        testId="docx-menu-style"
        disabled={!props.canEdit}
      >
        {(close) => (
          <div class="flex max-h-[60vh] flex-col overflow-y-auto">
            <For each={props.paragraphStyles}>
              {(style) => (
                <PopoverItem
                  label={style.name}
                  active={style.id === props.paragraphStyle}
                  onClick={() => {
                    close();
                    props.onParagraphStyle(style.id);
                  }}
                />
              )}
            </For>
          </div>
        )}
      </RibbonPopover>
    </RibbonGroup>
  );
}

function homeTab(props: DocxRibbonProps): RibbonTab {
  return {
    id: 'home',
    label: 'Home',
    content: () => (
      <>
        <FontGroup {...props} />
        <ParagraphGroup {...props} />
        <StylesGroup {...props} />
        <RibbonGroup label="Editing" icon={<MagnifyingGlass />}>
          <RibbonLargeButton
            label="Find"
            aria-label="Find and replace"
            tooltip={{ content: 'Find and replace', shortcut: 'Mod+F' }}
            icon={<MagnifyingGlass />}
            onClick={() => props.onFind()}
          />
        </RibbonGroup>
      </>
    ),
  };
}

function CommentButton(props: DocxRibbonProps) {
  return (
    <RibbonLargeButton
      label="New Comment"
      aria-label="Comment on selection"
      tooltip={{ content: 'Comment on selection', shortcut: 'Mod+Alt+M' }}
      icon={<ChatCircleText />}
      disabled={!props.canComment}
      onClick={() => props.onComment()}
    />
  );
}

function insertTab(props: DocxRibbonProps): RibbonTab {
  const ro = () => !props.canEdit;
  return {
    id: 'insert',
    label: 'Insert',
    content: () => (
      <>
        <RibbonGroup label="Tables" icon={<Table />}>
          <RibbonLargeButton
            label="Table"
            aria-label="Insert table"
            icon={<Table />}
            disabled={ro()}
            onClick={() => props.onInsertTable()}
          />
        </RibbonGroup>
        <RibbonGroup label="Notes" icon={<AsteriskSimple />}>
          <RibbonStack>
            <RibbonTextButton
              aria-label="Footnote"
              disabled={ro() || !props.inBody}
              onClick={() => props.onInsertNote(false)}
            >
              <AsteriskSimple />
              Footnote
            </RibbonTextButton>
            <RibbonTextButton
              aria-label="Endnote"
              disabled={ro() || !props.inBody}
              onClick={() => props.onInsertNote(true)}
            >
              <Note />
              Endnote
            </RibbonTextButton>
          </RibbonStack>
        </RibbonGroup>
        <RibbonGroup label="Comments" icon={<ChatCircleText />}>
          <CommentButton {...props} />
        </RibbonGroup>
      </>
    ),
  };
}

function reviewTab(props: DocxRibbonProps): RibbonTab {
  const ro = () => !props.canEdit;
  return {
    id: 'review',
    label: 'Review',
    content: () => (
      <>
        <RibbonGroup label="Comments" icon={<ChatCircleText />}>
          <CommentButton {...props} />
        </RibbonGroup>
        <RibbonGroup label="Tracking" icon={<GitDiff />}>
          <RibbonLargeButton
            label="Track Changes"
            aria-label={
              props.tracking ? 'Stop tracking changes' : 'Track changes'
            }
            aria-pressed={props.tracking}
            data-docx-track-changes
            icon={<GitDiff />}
            disabled={ro()}
            onClick={() => props.onToggleTracking()}
          />
          <RibbonStack>
            <RibbonTextButton
              aria-label={
                props.showMarkup
                  ? 'Hide tracked changes'
                  : 'Show tracked changes'
              }
              aria-pressed={props.showMarkup}
              disabled={ro()}
              onClick={() => props.onToggleMarkup()}
            >
              <Show when={props.showMarkup} fallback={<EyeSlash />}>
                <Eye />
              </Show>
              Show Markup
            </RibbonTextButton>
          </RibbonStack>
        </RibbonGroup>
        <RibbonGroup label="Changes" icon={<Check />}>
          <RibbonPopover
            label="Accept changes"
            text="Accept"
            icon={<Check />}
            large
            testId="docx-menu-accept"
            disabled={ro()}
          >
            {(close) => (
              <>
                <PopoverItem
                  label="Accept change"
                  disabled={!props.onRevision}
                  onClick={() => {
                    close();
                    props.onAccept(false);
                  }}
                />
                <PopoverItem
                  label="Accept all changes"
                  onClick={() => {
                    close();
                    props.onAccept(true);
                  }}
                />
              </>
            )}
          </RibbonPopover>
          <RibbonPopover
            label="Reject changes"
            text="Reject"
            icon={<X />}
            large
            testId="docx-menu-reject"
            disabled={ro()}
          >
            {(close) => (
              <>
                <PopoverItem
                  label="Reject change"
                  disabled={!props.onRevision}
                  onClick={() => {
                    close();
                    props.onReject(false);
                  }}
                />
                <PopoverItem
                  label="Reject all changes"
                  onClick={() => {
                    close();
                    props.onReject(true);
                  }}
                />
              </>
            )}
          </RibbonPopover>
        </RibbonGroup>
      </>
    ),
  };
}

function tableTab(props: DocxRibbonProps): RibbonTab {
  const op = (value: DocxTableOp) => () => props.onTable(value);
  const icons: Partial<Record<DocxTableOp, () => JSX.Element>> = {
    rowAbove: () => <RowsPlusTop />,
    rowBelow: () => <RowsPlusBottom />,
    columnLeft: () => <ColumnsPlusLeft />,
    columnRight: () => <ColumnsPlusRight />,
  };
  const inserts = TABLE_OPS.filter((item) => icons[item.op]);
  const deletes = TABLE_OPS.filter((item) => !icons[item.op]);
  return {
    id: 'table',
    label: 'Table',
    contextual: true,
    content: () => (
      <>
        <RibbonGroup label="Rows & Columns" icon={<RowsPlusBottom />}>
          <RibbonStack>
            <For each={inserts.slice(0, 2)}>
              {(item) => (
                <RibbonTextButton
                  aria-label={item.label}
                  disabled={!props.canEdit}
                  onClick={op(item.op)}
                >
                  {icons[item.op]?.()}
                  {item.label}
                </RibbonTextButton>
              )}
            </For>
          </RibbonStack>
          <RibbonStack>
            <For each={inserts.slice(2)}>
              {(item) => (
                <RibbonTextButton
                  aria-label={item.label}
                  disabled={!props.canEdit}
                  onClick={op(item.op)}
                >
                  {icons[item.op]?.()}
                  {item.label}
                </RibbonTextButton>
              )}
            </For>
          </RibbonStack>
        </RibbonGroup>
        <RibbonGroup label="Delete" icon={<Trash />}>
          <RibbonPopover
            label="Delete rows, columns or the table"
            text="Delete"
            icon={<Trash />}
            large
            testId="docx-menu-table-delete"
            disabled={!props.canEdit}
          >
            {(close) => (
              <>
                <For each={deletes}>
                  {(item) => (
                    <>
                      <Show when={item.op === 'deleteTable'}>
                        <PopoverSeparator />
                      </Show>
                      <PopoverItem
                        label={item.label}
                        onClick={() => {
                          close();
                          props.onTable(item.op);
                        }}
                      />
                    </>
                  )}
                </For>
              </>
            )}
          </RibbonPopover>
        </RibbonGroup>
      </>
    ),
  };
}

/** The Word editor's tabs, for the ribbon and the phone's command sheet. */
export function docxRibbonTabs(props: DocxRibbonProps): RibbonTab[] {
  const tabs = [homeTab(props), insertTab(props), reviewTab(props)];
  return props.inTable ? [...tabs, tableTab(props)] : tabs;
}

/** Formatting and document actions for the Word editor. */
export function DocxRibbon(props: DocxRibbonProps) {
  return (
    <OfficeRibbon
      tabs={docxRibbonTabs(props)}
      testIdPrefix="docx"
      tabsOnlyStorage={useRibbonTabsOnlyStorage('docx')}
      keepFocus
      refocus={() => props.onRefocus?.()}
      start={
        <Show when={props.canEdit}>
          <RibbonButton
            aria-label="Undo"
            tooltip={{ content: 'Undo', shortcut: 'Mod+Z' }}
            onClick={() => props.onUndo()}
          >
            <ArrowCounterClockwise />
          </RibbonButton>
          <RibbonButton
            aria-label="Redo"
            tooltip={{ content: 'Redo', shortcut: 'Mod+Shift+Z' }}
            onClick={() => props.onRedo()}
          >
            <ArrowClockwise />
          </RibbonButton>
          <div class="mx-1 h-4 w-px bg-edge-muted" />
        </Show>
      }
    />
  );
}

/**
 * The Word editor's commands on a phone: Undo and Redo, and buttons that open
 * the ribbon's tabs as a sheet of tiles (`OfficeCommandSheet`), as Word for
 * iPhone does. Shown under the pages in place of the ribbon.
 */
export function DocxPhoneBar(props: DocxRibbonProps) {
  const [tab, setTab] = createSignal('home');
  const [open, setOpen] = createSignal(false);
  const show = (id: string) => {
    setTab(id);
    setOpen(true);
  };
  // Find and Comment open a bar or composer on the page, which the sheet
  // would cover: close it first.
  const sheetProps = mergeProps(props, {
    onFind: () => {
      setOpen(false);
      props.onFind();
    },
    onComment: () => {
      setOpen(false);
      props.onComment();
    },
  });
  return (
    <>
      <OfficePhoneBar keepFocus testId="docx-phone-toolbar">
        <Show when={props.canEdit}>
          <OfficePhoneButton
            label="Undo"
            icon={<ArrowCounterClockwise class="size-6 shrink-0" />}
            onClick={() => props.onUndo()}
          />
          <OfficePhoneButton
            label="Redo"
            icon={<ArrowClockwise class="size-6 shrink-0" />}
            onClick={() => props.onRedo()}
          />
          <OfficePhoneButton
            label="Format"
            icon={<TextAa class="size-6 shrink-0" />}
            data-testid="docx-phone-format"
            aria-haspopup="dialog"
            onClick={() => show('home')}
          />
          <OfficePhoneButton
            label="Insert"
            icon={<Plus class="size-6 shrink-0" />}
            data-testid="docx-phone-insert"
            aria-haspopup="dialog"
            onClick={() => show('insert')}
          />
        </Show>
        <OfficePhoneButton
          label="Comment on selection"
          icon={<ChatCircleText class="size-6 shrink-0" />}
          disabled={!props.canComment}
          onClick={() => props.onComment()}
        />
        <OfficePhoneButton
          label="Find and replace"
          icon={<MagnifyingGlass class="size-6 shrink-0" />}
          onClick={() => props.onFind()}
        />
        <OfficePhoneButton
          label="More commands"
          icon={<DotsThree class="size-6 shrink-0" />}
          data-testid="docx-phone-more"
          aria-haspopup="dialog"
          onClick={() => show(tab())}
        />
      </OfficePhoneBar>
      <Show when={open()}>
        <OfficeCommandSheet
          tabs={docxRibbonTabs(sheetProps)}
          activeTab={tab()}
          onTabChange={setTab}
          keepFocus
          testId="docx-phone-ribbon"
          onClose={() => setOpen(false)}
        />
      </Show>
    </>
  );
}
