/**
 * Right-click menus on the slide: what they offer depends on what was
 * clicked (empty slide, shapes, text being edited, a table, a chart, a
 * SmartArt graphic).
 */

import { MenuItem, MenuSeparator } from '@core/component/ContextMenu';
import type { Swatch } from '@core/component/OfficeRibbon/controls';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import AlignBottom from '@icon/system/regular/align-bottom.svg';
import AlignCenterHorizontal from '@icon/system/regular/align-center-horizontal.svg';
import AlignCenterVertical from '@icon/system/regular/align-center-vertical.svg';
import AlignLeft from '@icon/system/regular/align-left.svg';
import AlignRight from '@icon/system/regular/align-right.svg';
import AlignTop from '@icon/system/regular/align-top.svg';
import ArrowClockwise from '@icon/system/regular/arrow-clockwise.svg';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ArrowLineDown from '@icon/system/regular/arrow-line-down.svg';
import ArrowLineUp from '@icon/system/regular/arrow-line-up.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import ArrowsInLineHorizontal from '@icon/system/regular/arrows-in-line-horizontal.svg';
import ArrowsOutLineHorizontal from '@icon/system/regular/arrows-out-line-horizontal.svg';
import ChartBar from '@icon/system/regular/chart-bar.svg';
import ChatText from '@icon/system/regular/chat-text.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import ClipboardIcon from '@icon/system/regular/clipboard.svg';
import Columns from '@icon/system/regular/columns.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import CopySimple from '@icon/system/regular/copy-simple.svg';
import CropIcon from '@icon/system/regular/crop.svg';
import Eye from '@icon/system/regular/eye.svg';
import EyeSlash from '@icon/system/regular/eye-slash.svg';
import FlipHorizontal from '@icon/system/regular/flip-horizontal.svg';
import FlipVertical from '@icon/system/regular/flip-vertical.svg';
import GridFour from '@icon/system/regular/grid-four.svg';
import ImageIcon from '@icon/system/regular/image.svg';
import ImageSquare from '@icon/system/regular/image-square.svg';
import LayoutIcon from '@icon/system/regular/layout.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import LinkBreak from '@icon/system/regular/link-break.svg';
import ListBullets from '@icon/system/regular/list-bullets.svg';
import ListNumbers from '@icon/system/regular/list-numbers.svg';
import PaintBucket from '@icon/system/regular/paint-bucket.svg';
import PencilSimple from '@icon/system/regular/pencil-simple.svg';
import Plus from '@icon/system/regular/plus.svg';
import Rows from '@icon/system/regular/rows.svg';
import Ruler from '@icon/system/regular/ruler.svg';
import Scissors from '@icon/system/regular/scissors.svg';
import SelectionAll from '@icon/system/regular/selection-all.svg';
import SlidersHorizontal from '@icon/system/regular/sliders-horizontal.svg';
import Square from '@icon/system/regular/square.svg';
import Stack from '@icon/system/regular/stack.svg';
import TableIcon from '@icon/system/regular/table.svg';
import TextAa from '@icon/system/regular/text-aa.svg';
import TextAlignLeft from '@icon/system/regular/text-align-left.svg';
import Trash from '@icon/system/regular/trash.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { Telemetry } from '@macro-inc/observability';
import { copyFromMenu } from '@ui';
import { For, type JSX, Match, Show, Switch } from 'solid-js';
import type { AlignMode } from '../core/selection';
import type { EditorCommands } from '../primitives/create-editor-commands';
import { MenuSub, NoIcon } from './menu';
import { type SpellingMenu, SpellingMenuItems } from './spelling-menu';

/** What a right-click landed on. */
export type MenuTarget =
  | { kind: 'canvas' }
  | { kind: 'shapes' }
  | { kind: 'text' }
  | { kind: 'table' }
  | { kind: 'chart' }
  /** A drawing guide (by index among the deck's guides). */
  | { kind: 'guide'; index: number }
  | { kind: 'smartArt' };

/** View ▸ Guides and grid choices, and editing the deck's guides. */
export interface GuideMenuActions {
  /** Whether drawing guides show. */
  shown: boolean;
  toggle: () => void;
  gridlines: boolean;
  toggleGridlines: () => void;
  smartGuides: boolean;
  toggleSmartGuides: () => void;
  add: (orient: 'vertical' | 'horizontal') => void;
  remove: (index: number) => void;
  recolor: (index: number, color: string) => void;
}

export interface StageMenuActions {
  commands: EditorCommands;
  readonly: boolean;
  copy: () => void;
  cut: () => void;
  paste: () => void;
  canPaste: boolean;
  editText?: () => void;
  openFormatPane: (
    section?: 'shape' | 'effects' | 'picture' | 'text' | 'size' | 'background'
  ) => void;
  replacePicture?: () => void;
  /** Enters crop mode for the selected picture. */
  crop?: () => void;
  /** Enters Edit Points for the selected shape, when its points can be edited. */
  editPoints?: () => void;
  editChartData?: () => void;
  changeChartType?: () => void;
  /** The SmartArt items (Add Shape, Change Layout, Convert…). */
  smartArt?: () => JSX.Element;
  selectRows?: () => void;
  selectColumns?: () => void;
  selectTable?: () => void;
  layouts: string[];
  currentLayout?: string;
  swatches: Swatch[];
  newSlide: () => void;
  hideSlide: () => void;
  slideHidden: boolean;
  isPicture: boolean;
  isGroup: boolean;
  selectionCount: number;
  textShape: boolean;
  /** Saves the one selected shape as a picture. */
  savePicture?: () => void;
  /** The link of the clicked text or shape, if it has one. */
  link?: string;
  /** Opens the Insert/Edit Link dialog. */
  editLink: () => void;
  /** Follows a link (opens a web address, goes to a slide). */
  openLink: (link: string) => void;
  removeLink: () => void;
  /** Review ▸ New Comment on what was right-clicked. */
  newComment?: () => void;
  /** Corrections for a misspelled word that was right-clicked. */
  spelling?: SpellingMenu;
  /** Grid and Guides (the empty slide's menu) and a guide's own menu. */
  guides?: GuideMenuActions;
}

/** PowerPoint's Grid and Guides submenu of the slide's menu. */
function GridAndGuides(props: {
  actions: GuideMenuActions;
  readonly: boolean;
}) {
  return (
    <MenuSub text="Grid and Guides" icon={<GridFour class="size-4" />}>
      <MenuItem
        text="Guides"
        icon={props.actions.shown ? CheckIcon : NoIcon}
        shortcut="opt+f9"
        onClick={props.actions.toggle}
      />
      <MenuItem
        text="Gridlines"
        icon={props.actions.gridlines ? CheckIcon : NoIcon}
        onClick={props.actions.toggleGridlines}
      />
      <MenuItem
        text="Smart Guides"
        icon={props.actions.smartGuides ? CheckIcon : NoIcon}
        onClick={props.actions.toggleSmartGuides}
      />
      <MenuSeparator />
      <MenuItem
        text="Add Vertical Guide"
        icon={NoIcon}
        disabled={props.readonly}
        onClick={() => props.actions.add('vertical')}
      />
      <MenuItem
        text="Add Horizontal Guide"
        icon={NoIcon}
        disabled={props.readonly}
        onClick={() => props.actions.add('horizontal')}
      />
    </MenuSub>
  );
}

async function copyLink(link: string) {
  try {
    await navigator.clipboard.writeText(link.replace(/^mailto:/i, ''));
    return true;
  } catch (error) {
    Telemetry.error(error, { surface: 'pptx-editor' });
    toast.failure('Could not copy link');
    return false;
  }
}

/** Link…, or Edit/Open/Copy/Remove Link for something linked. */
function LinkItems(props: { a: StageMenuActions }) {
  const ro = () => props.a.readonly;
  return (
    <Show
      when={props.a.link}
      fallback={
        <MenuItem
          text="Link…"
          icon={LinkIcon}
          shortcut="cmd+k"
          disabled={ro()}
          onClick={() => props.a.editLink()}
        />
      }
    >
      {(link) => (
        <>
          <MenuItem
            text="Edit link…"
            icon={LinkIcon}
            shortcut="cmd+k"
            disabled={ro()}
            onClick={() => props.a.editLink()}
          />
          <MenuItem
            text="Open link"
            icon={ArrowSquareOut}
            onClick={() => props.a.openLink(link())}
          />
          <Show when={!link().startsWith('#')}>
            <MenuItem
              text="Copy link"
              icon={CopyIcon}
              onClick={() =>
                fireAndForget(
                  copyFromMenu(() => copyLink(link())),
                  'pptx-editor'
                )
              }
            />
          </Show>
          <MenuItem
            text="Remove link"
            icon={LinkBreak}
            disabled={ro()}
            onClick={() => props.a.removeLink()}
          />
        </>
      )}
    </Show>
  );
}

function ClipboardItems(props: { a: StageMenuActions; copyOnly?: boolean }) {
  return (
    <>
      <Show when={!props.copyOnly}>
        <MenuItem
          text="Cut"
          icon={Scissors}
          shortcut="cmd+x"
          disabled={props.a.readonly}
          onClick={props.a.cut}
        />
      </Show>
      <MenuItem
        text="Copy"
        icon={CopyIcon}
        shortcut="cmd+c"
        onClick={props.a.copy}
      />
      <MenuItem
        text="Paste"
        icon={ClipboardIcon}
        shortcut="cmd+v"
        disabled={props.a.readonly || !props.a.canPaste}
        onClick={props.a.paste}
      />
    </>
  );
}

function ArrangeItems(props: { a: StageMenuActions }) {
  const c = () => props.a.commands;
  const align = (mode: AlignMode) => () => c().alignShapes(mode);
  return (
    <>
      <MenuSub
        text="Group"
        icon={<Stack class="size-4" />}
        disabled={props.a.readonly}
      >
        <MenuItem
          text="Group"
          shortcut="cmd+g"
          disabled={props.a.selectionCount < 2}
          onClick={() => fireAndForget(c().group(), 'pptx-editor')}
        />
        <MenuItem
          text="Ungroup"
          shortcut="cmd+shift+g"
          disabled={!props.a.isGroup}
          onClick={() => fireAndForget(c().ungroup(), 'pptx-editor')}
        />
      </MenuSub>
      <MenuSub
        text="Bring to front"
        icon={<ArrowLineUp class="size-4" />}
        disabled={props.a.readonly}
      >
        <MenuItem
          text="Bring to front"
          shortcut="cmd+shift+]"
          onClick={() => c().arrange('front')}
        />
        <MenuItem
          text="Bring forward"
          shortcut="cmd+]"
          onClick={() => c().arrange('forward')}
        />
      </MenuSub>
      <MenuSub
        text="Send to back"
        icon={<ArrowLineDown class="size-4" />}
        disabled={props.a.readonly}
      >
        <MenuItem
          text="Send to back"
          shortcut="cmd+shift+["
          onClick={() => c().arrange('back')}
        />
        <MenuItem
          text="Send backward"
          shortcut="cmd+["
          onClick={() => c().arrange('backward')}
        />
      </MenuSub>
      <MenuSub
        text="Align"
        icon={<AlignLeft class="size-4" />}
        disabled={props.a.readonly}
      >
        <MenuItem text="Align left" icon={AlignLeft} onClick={align('left')} />
        <MenuItem
          text="Align center"
          icon={AlignCenterHorizontal}
          onClick={align('center')}
        />
        <MenuItem
          text="Align right"
          icon={AlignRight}
          onClick={align('right')}
        />
        <MenuSeparator />
        <MenuItem text="Align top" icon={AlignTop} onClick={align('top')} />
        <MenuItem
          text="Align middle"
          icon={AlignCenterVertical}
          onClick={align('middle')}
        />
        <MenuItem
          text="Align bottom"
          icon={AlignBottom}
          onClick={align('bottom')}
        />
        <MenuSeparator />
        <MenuItem
          text="Distribute horizontally"
          disabled={props.a.selectionCount === 2}
          onClick={align('distributeH')}
        />
        <MenuItem
          text="Distribute vertically"
          disabled={props.a.selectionCount === 2}
          onClick={align('distributeV')}
        />
      </MenuSub>
      <MenuSub
        text="Rotate"
        icon={<ArrowClockwise class="size-4" />}
        disabled={props.a.readonly}
      >
        <MenuItem
          text="Rotate right 90°"
          icon={ArrowClockwise}
          onClick={() => c().rotate('right90')}
        />
        <MenuItem
          text="Rotate left 90°"
          icon={ArrowCounterClockwise}
          onClick={() => c().rotate('left90')}
        />
        <MenuItem
          text="Flip vertical"
          icon={FlipVertical}
          onClick={() => c().rotate('flipV')}
        />
        <MenuItem
          text="Flip horizontal"
          icon={FlipHorizontal}
          onClick={() => c().rotate('flipH')}
        />
      </MenuSub>
    </>
  );
}

function ColorSub(props: {
  text: string;
  icon: JSX.Element;
  swatches: Swatch[];
  noneLabel?: string;
  disabled?: boolean;
  onPick: (value: string | null) => void;
}) {
  return (
    <MenuSub text={props.text} icon={props.icon} disabled={props.disabled}>
      <div class="grid grid-cols-8 gap-1 p-1.5">
        <For each={props.swatches}>
          {(s) => (
            <ContextMenu.Item
              class="size-5 rounded-sm border border-edge-muted outline-none data-[highlighted]:ring-2 data-[highlighted]:ring-accent"
              style={{ background: s.css }}
              aria-label={s.label}
              title={s.label}
              onSelect={() => props.onPick(s.value)}
            />
          )}
        </For>
      </div>
      <Show when={props.noneLabel}>
        <MenuItem text={props.noneLabel} onClick={() => props.onPick(null)} />
      </Show>
    </MenuSub>
  );
}

/** The menu for a target. */
export function StageMenuItems(props: {
  target: MenuTarget;
  a: StageMenuActions;
}) {
  const a = () => props.a;
  const c = () => props.a.commands;
  const ro = () => props.a.readonly;
  return (
    <>
      <Show when={a().spelling}>
        {(menu) => <SpellingMenuItems menu={menu()} />}
      </Show>
      <Switch>
        <Match when={props.target.kind === 'canvas'}>
          <ClipboardItems a={a()} copyOnly />
          <MenuSeparator />
          <MenuItem
            text="Select all"
            icon={SelectionAll}
            shortcut="cmd+a"
            onClick={() => c().selectAll()}
          />
          <MenuSeparator />
          <MenuItem
            text="New slide"
            icon={Plus}
            shortcut="cmd+m"
            disabled={ro()}
            onClick={a().newSlide}
          />
          <Show when={a().layouts.length > 0}>
            <MenuSub
              text="Layout"
              icon={<LayoutIcon class="size-4" />}
              disabled={ro()}
            >
              <For each={a().layouts}>
                {(layout) => (
                  <MenuItem
                    text={layout}
                    icon={layout === a().currentLayout ? CheckIcon : NoIcon}
                    onClick={() =>
                      fireAndForget(c().setLayout(layout), 'pptx-editor')
                    }
                  />
                )}
              </For>
            </MenuSub>
          </Show>
          <MenuItem
            text={a().slideHidden ? 'Unhide slide' : 'Hide slide'}
            icon={a().slideHidden ? Eye : EyeSlash}
            disabled={ro()}
            onClick={a().hideSlide}
          />
          <MenuSeparator />
          <Show when={a().guides}>
            {(actions) => <GridAndGuides actions={actions()} readonly={ro()} />}
          </Show>
          <MenuItem
            text="Format background…"
            icon={PaintBucket}
            disabled={ro()}
            onClick={() => a().openFormatPane('background')}
          />
        </Match>
        <Match
          when={
            props.target.kind === 'guide' && a().guides
              ? { actions: a().guides!, index: props.target.index }
              : undefined
          }
        >
          {(guide) => (
            <>
              <MenuItem
                text="Add Vertical Guide"
                disabled={ro()}
                onClick={() => guide().actions.add('vertical')}
              />
              <MenuItem
                text="Add Horizontal Guide"
                disabled={ro()}
                onClick={() => guide().actions.add('horizontal')}
              />
              <MenuSeparator />
              <ColorSub
                text="Color"
                icon={<PaintBucket class="size-4" />}
                swatches={a().swatches}
                disabled={ro()}
                onPick={(v) => v && guide().actions.recolor(guide().index, v)}
              />
              <MenuItem
                text="Delete"
                icon={Trash}
                disabled={ro()}
                onClick={() => guide().actions.remove(guide().index)}
              />
            </>
          )}
        </Match>
        <Match when={props.target.kind === 'text'}>
          <ClipboardItems a={a()} />
          <MenuSeparator />
          <MenuItem
            text="Font…"
            icon={TextAa}
            disabled={ro()}
            onClick={() => a().openFormatPane('text')}
          />
          <MenuItem
            text="Paragraph…"
            icon={ListBullets}
            disabled={ro()}
            onClick={() => a().openFormatPane('text')}
          />
          <MenuSub
            text="Bullets"
            icon={<ListBullets class="size-4" />}
            disabled={ro()}
          >
            <MenuItem
              text="None"
              onClick={() =>
                fireAndForget(c().setBullets({ kind: 'none' }), 'pptx-editor')
              }
            />
            <For each={['•', '○', '▪', '➢', '✓', '–']}>
              {(char) => (
                <MenuItem
                  text={`${char}  Bullet`}
                  onClick={() =>
                    fireAndForget(
                      c().setBullets({ kind: 'char', char }),
                      'pptx-editor'
                    )
                  }
                />
              )}
            </For>
          </MenuSub>
          <MenuSub
            text="Numbering"
            icon={<ListNumbers class="size-4" />}
            disabled={ro()}
          >
            <MenuItem
              text="None"
              onClick={() =>
                fireAndForget(c().setBullets({ kind: 'none' }), 'pptx-editor')
              }
            />
            <For
              each={[
                ['arabicPeriod', '1. 2. 3.'],
                ['arabicParenR', '1) 2) 3)'],
                ['romanUcPeriod', 'I. II. III.'],
                ['alphaUcPeriod', 'A. B. C.'],
                ['alphaLcParenR', 'a) b) c)'],
              ]}
            >
              {([scheme, label]) => (
                <MenuItem
                  text={label}
                  onClick={() =>
                    fireAndForget(
                      c().setBullets({ kind: 'number', scheme, start: 1 }),
                      'pptx-editor'
                    )
                  }
                />
              )}
            </For>
          </MenuSub>
          <LinkItems a={a()} />
          <MenuSeparator />
          <MenuItem
            text="Select all"
            icon={SelectionAll}
            shortcut="cmd+a"
            onClick={() => c().selectAll()}
          />
        </Match>
        <Match when={props.target.kind === 'table'}>
          <ClipboardItems a={a()} />
          <MenuSeparator />
          <MenuSub text="Insert" icon={<Plus class="size-4" />} disabled={ro()}>
            <MenuItem
              text="Insert rows above"
              icon={Rows}
              onClick={() =>
                fireAndForget(c().insertRows('above'), 'pptx-editor')
              }
            />
            <MenuItem
              text="Insert rows below"
              icon={Rows}
              onClick={() =>
                fireAndForget(c().insertRows('below'), 'pptx-editor')
              }
            />
            <MenuItem
              text="Insert columns left"
              icon={Columns}
              onClick={() =>
                fireAndForget(c().insertColumns('left'), 'pptx-editor')
              }
            />
            <MenuItem
              text="Insert columns right"
              icon={Columns}
              onClick={() =>
                fireAndForget(c().insertColumns('right'), 'pptx-editor')
              }
            />
          </MenuSub>
          <MenuSub
            text="Delete"
            icon={<Trash class="size-4" />}
            disabled={ro()}
          >
            <MenuItem
              text="Delete rows"
              onClick={() => fireAndForget(c().deleteRows(), 'pptx-editor')}
            />
            <MenuItem
              text="Delete columns"
              onClick={() => fireAndForget(c().deleteColumns(), 'pptx-editor')}
            />
            <MenuItem
              text="Delete table"
              onClick={() => fireAndForget(c().deleteTable(), 'pptx-editor')}
            />
          </MenuSub>
          <MenuSub text="Select" icon={<TableIcon class="size-4" />}>
            <MenuItem text="Select row" onClick={() => a().selectRows?.()} />
            <MenuItem
              text="Select column"
              onClick={() => a().selectColumns?.()}
            />
            <MenuItem text="Select table" onClick={() => a().selectTable?.()} />
          </MenuSub>
          <MenuItem
            text="Merge cells"
            icon={ArrowsInLineHorizontal}
            disabled={ro() || !c().canMerge()}
            onClick={() => fireAndForget(c().mergeCells(), 'pptx-editor')}
          />
          <MenuItem
            text="Split cells"
            icon={ArrowsOutLineHorizontal}
            disabled={ro() || !c().canSplit()}
            onClick={() => fireAndForget(c().splitCells(), 'pptx-editor')}
          />
          <MenuSeparator />
          <ColorSub
            text="Shading"
            icon={<PaintBucket class="size-4" />}
            swatches={a().swatches}
            noneLabel="No fill"
            disabled={ro()}
            onPick={(v) => fireAndForget(c().fillCells(v), 'pptx-editor')}
          />
          <MenuSub
            text="Borders"
            icon={<Square class="size-4" />}
            disabled={ro()}
          >
            <For
              each={
                [
                  ['all', 'All borders'],
                  ['outside', 'Outside borders'],
                  ['inside', 'Inside borders'],
                  ['top', 'Top border'],
                  ['bottom', 'Bottom border'],
                  ['left', 'Left border'],
                  ['right', 'Right border'],
                  ['insideHorizontal', 'Inside horizontal border'],
                  ['insideVertical', 'Inside vertical border'],
                ] as const
              }
            >
              {([edges, label]) => (
                <MenuItem
                  text={label}
                  onClick={() =>
                    fireAndForget(c().borderCells(edges), 'pptx-editor')
                  }
                />
              )}
            </For>
            <MenuSeparator />
            <MenuItem
              text="No border"
              onClick={() =>
                fireAndForget(c().borderCells('all', true), 'pptx-editor')
              }
            />
          </MenuSub>
          <MenuSub
            text="Align text"
            icon={<TextAlignLeft class="size-4" />}
            disabled={ro()}
          >
            <MenuItem
              text="Left"
              icon={AlignLeft}
              onClick={() =>
                fireAndForget(c().alignCells('left'), 'pptx-editor')
              }
            />
            <MenuItem
              text="Center"
              icon={AlignCenterHorizontal}
              onClick={() =>
                fireAndForget(c().alignCells('center'), 'pptx-editor')
              }
            />
            <MenuItem
              text="Right"
              icon={AlignRight}
              onClick={() =>
                fireAndForget(c().alignCells('right'), 'pptx-editor')
              }
            />
            <MenuSeparator />
            <MenuItem
              text="Top"
              icon={AlignTop}
              onClick={() =>
                fireAndForget(c().anchorCells('top'), 'pptx-editor')
              }
            />
            <MenuItem
              text="Middle"
              icon={AlignCenterVertical}
              onClick={() =>
                fireAndForget(c().anchorCells('middle'), 'pptx-editor')
              }
            />
            <MenuItem
              text="Bottom"
              icon={AlignBottom}
              onClick={() =>
                fireAndForget(c().anchorCells('bottom'), 'pptx-editor')
              }
            />
          </MenuSub>
          <MenuItem
            text="Distribute rows"
            icon={Rows}
            disabled={ro()}
            onClick={() => fireAndForget(c().distributeRows(), 'pptx-editor')}
          />
          <MenuItem
            text="Distribute columns"
            icon={Columns}
            disabled={ro()}
            onClick={() =>
              fireAndForget(c().distributeColumns(), 'pptx-editor')
            }
          />
          <MenuSeparator />
          <ArrangeItems a={a()} />
          <MenuItem
            text="Format shape…"
            icon={SlidersHorizontal}
            disabled={ro()}
            onClick={() => a().openFormatPane('shape')}
          />
        </Match>
        <Match when={props.target.kind === 'chart'}>
          <ClipboardItems a={a()} />
          <MenuSeparator />
          <Show when={a().editChartData}>
            <MenuItem
              text="Edit data…"
              icon={TableIcon}
              disabled={ro()}
              onClick={() => a().editChartData?.()}
            />
          </Show>
          <Show when={a().changeChartType}>
            <MenuItem
              text="Change chart type…"
              icon={ChartBar}
              disabled={ro()}
              onClick={() => a().changeChartType?.()}
            />
          </Show>
          <MenuSeparator />
          <ArrangeItems a={a()} />
          <MenuItem
            text="Format chart area…"
            icon={SlidersHorizontal}
            disabled={ro()}
            onClick={() => a().openFormatPane('shape')}
          />
          <MenuSeparator />
          <MenuItem
            text="Delete"
            icon={Trash}
            shortcut="delete"
            disabled={ro()}
            onClick={() =>
              fireAndForget(a().commands.deleteSelection(), 'pptx-editor')
            }
          />
        </Match>
        <Match when={props.target.kind === 'smartArt'}>
          <ClipboardItems a={a()} />
          <MenuSeparator />
          {a().smartArt?.()}
          <MenuSeparator />
          <ArrangeItems a={a()} />
          <MenuItem
            text="Size and position…"
            icon={Ruler}
            disabled={ro()}
            onClick={() => a().openFormatPane('size')}
          />
          <MenuSeparator />
          <MenuItem
            text="Delete"
            icon={Trash}
            shortcut="delete"
            disabled={ro()}
            onClick={() =>
              fireAndForget(a().commands.deleteSelection(), 'pptx-editor')
            }
          />
        </Match>
        <Match when={props.target.kind === 'shapes'}>
          <ClipboardItems a={a()} />
          <MenuItem
            text="Duplicate"
            icon={CopySimple}
            shortcut="cmd+d"
            disabled={ro()}
            onClick={() =>
              fireAndForget(c().duplicateSelection(), 'pptx-editor')
            }
          />
          <MenuSeparator />
          <Show
            when={a().editText && a().textShape && a().selectionCount === 1}
          >
            <MenuItem
              text="Edit text"
              icon={PencilSimple}
              shortcut="enter"
              disabled={ro()}
              onClick={() => a().editText?.()}
            />
          </Show>
          <Show when={a().editPoints && a().selectionCount === 1}>
            <MenuItem
              text="Edit Points"
              icon={PencilSimple}
              disabled={ro()}
              onClick={() => a().editPoints?.()}
            />
          </Show>
          <Show when={a().isPicture && a().replacePicture}>
            <MenuItem
              text="Change picture…"
              icon={ImageIcon}
              disabled={ro()}
              onClick={() => a().replacePicture?.()}
            />
          </Show>
          <Show when={a().isPicture && a().crop}>
            <MenuItem
              text="Crop"
              icon={CropIcon}
              disabled={ro()}
              onClick={() => a().crop?.()}
            />
          </Show>
          <ArrangeItems a={a()} />
          <Show when={a().selectionCount > 0}>
            <MenuSeparator />
            <LinkItems a={a()} />
          </Show>
          <MenuSeparator />
          <ColorSub
            text="Fill"
            icon={<PaintBucket class="size-4" />}
            swatches={a().swatches}
            noneLabel="No fill"
            disabled={ro()}
            onPick={(v) => fireAndForget(c().fillColor(v), 'pptx-editor')}
          />
          <ColorSub
            text="Outline"
            icon={<PencilSimple class="size-4" />}
            swatches={a().swatches}
            noneLabel="No outline"
            disabled={ro()}
            onPick={(v) =>
              fireAndForget(
                c().setLine(v ? { color: v } : { none: true }),
                'pptx-editor'
              )
            }
          />
          <MenuItem
            text="Size and position…"
            icon={Ruler}
            disabled={ro()}
            onClick={() => a().openFormatPane('size')}
          />
          <Show when={a().savePicture && a().selectionCount === 1}>
            <MenuItem
              text="Save as picture…"
              icon={ImageSquare}
              onClick={() => a().savePicture?.()}
            />
          </Show>
          <MenuItem
            text={a().isPicture ? 'Format picture…' : 'Format shape…'}
            icon={SlidersHorizontal}
            disabled={ro()}
            onClick={() =>
              a().openFormatPane(a().isPicture ? 'picture' : 'shape')
            }
          />
          <MenuSeparator />
          <MenuItem
            text="Delete"
            icon={Trash}
            shortcut="delete"
            disabled={ro()}
            onClick={() => fireAndForget(c().deleteSelection(), 'pptx-editor')}
          />
        </Match>
      </Switch>
      <Show when={a().newComment}>
        {(newComment) => (
          <>
            <MenuSeparator />
            <MenuItem
              text="New Comment"
              icon={ChatText}
              disabled={ro()}
              onClick={() => newComment()()}
            />
          </>
        )}
      </Show>
    </>
  );
}
