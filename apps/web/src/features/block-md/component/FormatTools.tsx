import {
  INSERT_HORIZONTAL_RULE_COMMAND,
  NODE_TRANSFORM,
  type NodeTransformType,
  type SelectionData,
  TRY_INSERT_EQUATION_COMMAND,
  TRY_INSERT_LINK_COMMAND,
  UNLINK_COMMAND,
} from '@core/component/LexicalMarkdown/plugins/';
import { CREATE_DRAFT_COMMENT_COMMAND } from '@core/component/LexicalMarkdown/plugins/comments/commentPlugin';
import {
  $getTextStyleState,
  type TextStyleState,
} from '@core/component/LexicalMarkdown/plugins/text-style/textStyle';
import { CLEAR_FORMATTING_COMMAND } from '@core/component/LexicalMarkdown/plugins/text-style/textStylePlugin';
import { editorFocusSignal } from '@core/component/LexicalMarkdown/utils';
import { toast } from '@core/component/Toast/Toast';
import { ENABLE_MARKDOWN_COMMENTS } from '@core/constant/featureFlags';
import type { ValidHotkey } from '@core/hotkey/types';
import { deepEqual } from '@core/util/compareUtils';
import CaretDown from '@icon/system/regular/caret-down.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import Check from '@icon/system/regular/check-square.svg';
import TextCode from '@icon/system/regular/code.svg';
import CodeBlock from '@icon/system/regular/code-block.svg';
import CornersIn from '@icon/system/regular/corners-in.svg';
import CornersOut from '@icon/system/regular/corners-out.svg';
import DotsThreeLarge from '@icon/system/regular/dots-three.svg';
import ThreeDots from '@icon/system/regular/dots-three.svg';
import Eraser from '@icon/system/regular/eraser.svg';
import MathIcon from '@icon/system/regular/function.svg';
import Grid from '@icon/system/regular/grid-four.svg';
import SnippetLinkIcon from '@icon/system/regular/link.svg';
import BrokenLinkIcon from '@icon/system/regular/link-break.svg';
import LinkIcon from '@icon/system/regular/link-simple.svg';
import ListBullets from '@icon/system/regular/list-bullets.svg';
import ListChecks from '@icon/system/regular/list-checks.svg';
import ListNumbers from '@icon/system/regular/list-numbers.svg';
import Minus from '@icon/system/regular/minus.svg';
import One from '@icon/system/regular/number-one.svg';
import TextHighlight from '@icon/system/regular/paint-roller.svg';
import PlusSquare from '@icon/system/regular/plus-square.svg';
import Quote from '@icon/system/regular/quotes.svg';
import TextAA from '@icon/system/regular/text-aa.svg';
import TextBold from '@icon/system/regular/text-b.svg';
import TextH from '@icon/system/regular/text-h.svg';
import TextH4 from '@icon/system/regular/text-h-four.svg';
import TextH1 from '@icon/system/regular/text-h-one.svg';
import TextH3 from '@icon/system/regular/text-h-three.svg';
import TextH2 from '@icon/system/regular/text-h-two.svg';
import TextItalic from '@icon/system/regular/text-italic.svg';
import TextStriketrough from '@icon/system/regular/text-strikethrough.svg';
import TextSub from '@icon/system/regular/text-subscript.svg';
import TextSuper from '@icon/system/regular/text-superscript.svg';
import TextT from '@icon/system/regular/text-t.svg';
import TextUnderline from '@icon/system/regular/text-underline.svg';
import {
  $isTableCellNode,
  $isTableSelection,
  $mergeCells,
  $unmergeCell,
} from '@lexical/table';
import type { ElementName } from '@macro-inc/lexical-core';
import { createElementSize } from '@solid-primitives/resize-observer';
import {
  Button,
  type ButtonSize,
  Dropdown,
  Hotkey,
  SingleSelectCheck,
  Toolbar,
} from '@ui';
import {
  $getSelection,
  $isRangeSelection,
  COMMAND_PRIORITY_LOW,
  FOCUS_COMMAND,
  FORMAT_TEXT_COMMAND,
  type LexicalEditor,
  type TextFormatType,
} from 'lexical';
import {
  type Accessor,
  type Component,
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  onCleanup,
  type ParentProps,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { useMarkdownDocument } from '../context/markdown-document-context';
import { CommentButton } from './CommentButton';
import { MediaSelector } from './MediaSelector';
import { TableInsert } from './TableInsert';
import { AlignMenu, ColorMenu, type MenuFocus } from './TextStyleMenus';

/**
 * Below this editor column width the selection toolbar moves Underline,
 * Strikethrough and Code back into its overflow, so it fits one row: the full
 * bar is about 663px with its longest block label (Numbered List), plus 8px of
 * edge padding on each side.
 */
const COMPACT_TOOLBAR_COLUMN_WIDTH = 680;

/** Merge cells and Split cell each add a 28px button and a 2px gap. */
const TABLE_CELL_ACTION_WIDTH = 30;

/**
 * Whether focus sits on something outside the toolbar and its menus, as after
 * a press elsewhere closed them.
 */
function focusMovedAway() {
  const active = document.activeElement;
  if (!active || active === document.body) return false;
  return !active.closest('[role="toolbar"], [role="menu"]');
}

/**
 * Whether the selection toolbar is in its compact layout: the editor column
 * is narrower than 680px, plus the width of the table cell actions it shows.
 */
export function createCompactToolbar(
  editor: Accessor<LexicalEditor | undefined>,
  selection: Accessor<SelectionData | undefined>
): Accessor<boolean> {
  const [root, setRoot] = createSignal<HTMLElement>();
  createEffect(() => {
    const editor_ = editor();
    if (!editor_) return;
    onCleanup(
      editor_.registerRootListener((element) => {
        setRoot(element ?? undefined);
      })
    );
  });
  const columnSize = createElementSize(root);
  const tableCellActions = () => {
    const current = selection();
    return (
      (Number(!!current?.onMergableCells) +
        Number(!!current?.onSplittableCells)) *
      TABLE_CELL_ACTION_WIDTH
    );
  };
  return () =>
    (columnSize.width ?? Number.POSITIVE_INFINITY) <
    COMPACT_TOOLBAR_COLUMN_WIDTH + tableCellActions();
}

function VerticalBar() {
  return <div class="w-px mx-1 h-full bg-edge"></div>;
}

type DropdownItemProps = {
  label: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
  show: boolean;
  themeClass?: string;
  before?: () => JSX.Element;
};

export const NodeMenuOptions: Record<ElementName, DropdownItemProps> = {
  paragraph: {
    label: 'Body',
    icon: TextT,
    show: false,
    themeClass: '',
  },
  heading1: {
    label: 'Heading 1',
    icon: TextH1,
    show: true,
    themeClass: 'text-[1.15em] font-bold',
  },
  heading2: {
    label: 'Heading 2',
    icon: TextH2,
    show: true,
    themeClass: 'text-[1.07em] font-bold',
  },
  heading3: {
    label: 'Heading 3',
    icon: TextH3,
    show: true,
    themeClass: 'text-[1.03em] font-bold',
  },
  heading4: {
    label: 'Heading 4',
    icon: TextH4,
    show: true,
    themeClass: 'text-[1em] font-semibold',
  },
  quote: { label: 'Quote', icon: Quote, show: true, themeClass: 'italic' },
  code: { label: 'Code', icon: CodeBlock, show: true, themeClass: 'font-mono' },
  'custom-code': {
    label: 'Code',
    icon: CodeBlock,
    show: false,
    themeClass: 'font-mono',
  },
  'list-bullet': {
    label: 'Bullet List',
    icon: ListBullets,
    show: true,
    before: () => <div class="bg-ink size-1.5 rounded-full ml-1.5 mr-3" />,
  },
  'list-number': {
    label: 'Numbered List',
    icon: ListNumbers,
    show: true,
    before: () => <One class="size-4 mr-2" />,
  },
  'list-check': {
    label: 'Checklist',
    icon: ListChecks,
    show: true,
    before: () => <Check class="size-4 mr-2" />,
  },
  link: { label: 'Link', icon: LinkIcon, show: false, themeClass: '' },
} as const;

type InlineFormat =
  | 'bold'
  | 'italic'
  | 'underline'
  | 'strikethrough'
  | 'highlight'
  | 'code'
  | 'superscript'
  | 'subscript';

const InlineIcons: Record<
  InlineFormat,
  Component<JSX.SvgSVGAttributes<SVGSVGElement>>
> = {
  bold: TextBold,
  italic: TextItalic,
  underline: TextUnderline,
  strikethrough: TextStriketrough,
  highlight: TextHighlight,
  code: TextCode,
  superscript: TextSuper,
  subscript: TextSub,
} as const;

const InlineShortcuts: Partial<Record<InlineFormat, ValidHotkey>> = {
  bold: 'cmd+b',
  italic: 'cmd+i',
  underline: 'cmd+u',
  strikethrough: 'shift+cmd+x',
  highlight: 'shift+cmd+h',
  code: 'cmd+e',
} as const;

const InlineLabels: Record<InlineFormat, string> = {
  bold: 'Bold',
  italic: 'Italic',
  underline: 'Underline',
  strikethrough: 'Strikethrough',
  highlight: 'Highlight',
  code: 'Inline code',
  superscript: 'Superscript',
  subscript: 'Subscript',
} as const;

const isInlineFormatActive = (
  selection: SelectionData | undefined,
  format: InlineFormat
) => !!selection?.[format];

const hasActiveInlineFormat = (
  selection: SelectionData | undefined,
  formats: InlineFormat[]
) => formats.some((format) => isInlineFormatActive(selection, format));

const isElementFormatActive = (
  selection: SelectionData | undefined,
  format: ElementName
) => !!selection?.elementsInRange?.has(format);

const hasActiveElementFormat = (
  selection: SelectionData | undefined,
  formats: ElementName[]
) => formats.some((format) => isElementFormatActive(selection, format));

const InlineFormatButton = (props: {
  format: InlineFormat;
  selection: () => SelectionData | undefined;
  onClick: (e: MouseEvent) => void;
  buttonIsDisabled: Accessor<boolean>;
  size?: ButtonSize;
}) => {
  const icon = InlineIcons[props.format];
  const isActive = () => isInlineFormatActive(props.selection(), props.format);
  return (
    <Button
      aria-label={InlineLabels[props.format]}
      tooltip={{
        content: InlineLabels[props.format],
        shortcut: InlineShortcuts[props.format],
      }}
      size={props.size ?? 'icon-sm'}
      variant="ghost"
      aria-pressed={isActive()}
      onClick={(e: MouseEvent | KeyboardEvent) =>
        props.onClick(e as MouseEvent)
      }
      disabled={props.buttonIsDisabled()}
    >
      <Dynamic component={icon} class="size-4" />
    </Button>
  );
};

const InlineFormatMenuItem = (props: {
  format: InlineFormat;
  selection: () => SelectionData | undefined;
  onClick: () => void;
  buttonIsDisabled: Accessor<boolean>;
}) => {
  const icon = InlineIcons[props.format];
  const isActive = () => isInlineFormatActive(props.selection(), props.format);
  return (
    <Dropdown.Item
      onSelect={props.onClick}
      disabled={props.buttonIsDisabled()}
      class={isActive() ? 'text-ink' : ''}
      role="menuitemcheckbox"
      aria-checked={isActive()}
    >
      <Dynamic component={icon} class="size-4 shrink-0" />
      <span class="flex-1 truncate">{InlineLabels[props.format]}</span>
      <Show when={InlineShortcuts[props.format]}>
        {(shortcut) => <Hotkey shortcut={shortcut()} theme="subtle" />}
      </Show>
      <SingleSelectCheck active={isActive()} />
    </Dropdown.Item>
  );
};

export const ElementFormatButton = (props: {
  format: ElementName;
  selection: () => SelectionData | undefined;
  onClick: (e: MouseEvent) => void;
  buttonIsDisabled: Accessor<boolean>;
  size?: ButtonSize;
}) => {
  const name = NodeMenuOptions[props.format]?.label || 'Body';
  const icon = NodeMenuOptions[props.format]?.icon;
  return (
    <Button
      tooltip={name}
      size={props.size ?? 'icon-sm'}
      variant="ghost"
      aria-pressed={isElementFormatActive(props.selection(), props.format)}
      onClick={(e: MouseEvent | KeyboardEvent) =>
        props.onClick(e as MouseEvent)
      }
      disabled={props.buttonIsDisabled()}
    >
      <Dynamic component={icon} class="size-4" />
    </Button>
  );
};

const ElementFormatMenuItem = (
  props: ParentProps<{
    format: ElementName;
    selection: () => SelectionData | undefined;
    onClick: () => void;
    useIcon?: boolean;
    useStyle?: boolean;
    buttonIsDisabled: Accessor<boolean>;
  }>
) => {
  const name = NodeMenuOptions[props.format]?.label || 'Text';
  const themeClass = NodeMenuOptions[props.format]?.themeClass || '';
  const before = NodeMenuOptions[props.format]?.before;
  const isActive = () => isElementFormatActive(props.selection(), props.format);
  const inner = () => {
    if (props.useStyle) {
      return (
        <span class={themeClass + ' flex items-center gap-0 justify-start'}>
          {before?.()}
          {name}
        </span>
      );
    }
    return <span>{name}</span>;
  };
  const icon = () =>
    props.useIcon ? NodeMenuOptions[props.format]?.icon : undefined;
  return (
    <Dropdown.Item
      onSelect={props.onClick}
      disabled={props.buttonIsDisabled()}
      class={isActive() ? 'text-ink' : ''}
      role="menuitemradio"
      aria-checked={isActive()}
    >
      <Show when={icon()}>
        {(IconComp) => (
          <Dynamic component={IconComp()} class="size-4 shrink-0" />
        )}
      </Show>
      <span class="flex-1 truncate">{inner()}</span>
      <SingleSelectCheck active={isActive()} />
    </Dropdown.Item>
  );
};

export function FormatTools(props: {
  withinPopup?: boolean;
  size?: ButtonSize;
  onRequestLink?: () => void;
  /** Selection toolbar: copies a link to the selected snippet. */
  onCopyLink?: () => void;
  /** Selection toolbar: contextual block actions after the Body menu. */
  blockActions?: JSX.Element;
  /** Selection toolbar: the comment button, after Link. */
  commentButton?: JSX.Element;
}) {
  const { permissions, state } = useMarkdownDocument();
  const { md: mdData, error: editorError } = state.editor;
  const buttonSize = () => props.size ?? 'icon-sm';
  const editor = () => mdData.editor;
  const titleEditor = () => mdData.titleEditor;
  const selection = () => mdData.selection;
  const { isGenerating, generatedAndWaiting } = state.generation;

  const [editorHasFocus, setEditorHasFocus] = createSignal(false);
  const [, setTitleEditorHasFocus] = createSignal(false);

  const [moreOptionsOpen, setMoreOptionsOpen] = createSignal(false);

  const [lastFocusedEditor, setLastFocusedEditor] =
    createSignal<LexicalEditor>();

  const editAccess = permissions.canEdit;
  const canEdit = () => editAccess();

  const canComment = ENABLE_MARKDOWN_COMMENTS
    ? permissions.canComment
    : () => false;

  const buttonIsDisabled = createMemo(() => {
    return !(
      canEdit() &&
      !isGenerating() &&
      !generatedAndWaiting() &&
      editorError() === null
    );
  });
  const commentButtonIsDisabled = createMemo(() => {
    return !(
      canComment() &&
      !isGenerating() &&
      !generatedAndWaiting() &&
      editorError() === null
    );
  });
  const cleanups: Array<() => void> = [];

  // The selection toolbar's color and alignment checks.
  const [textStyle, setTextStyle] = createSignal<TextStyleState | null>(null, {
    equals: deepEqual,
  });
  const readTextStyle = (currentEditor: LexicalEditor) =>
    currentEditor.getEditorState().read(() => {
      const lexicalSelection = $getSelection();
      return $isRangeSelection(lexicalSelection)
        ? $getTextStyleState(lexicalSelection)
        : null;
    });

  function handleLink(e?: MouseEvent | KeyboardEvent) {
    e?.preventDefault();
    e?.stopPropagation();

    const currentEditor = editor();
    if (currentEditor === undefined) return;
    if (selection()?.hasLinks) {
      currentEditor.dispatchCommand(UNLINK_COMMAND, undefined);
      setTimeout(() => {
        currentEditor.focus();
      });
      return;
    }
    currentEditor.dispatchCommand(TRY_INSERT_LINK_COMMAND, undefined);
  }

  function handleInsertEquation() {
    const currentEditor = editor();
    if (currentEditor === undefined) return;
    currentEditor.dispatchCommand(TRY_INSERT_EQUATION_COMMAND, undefined);
  }

  function handleMergeCells() {
    editor()?.update(() => {
      const lexicalSelection = $getSelection();
      if (!$isTableSelection(lexicalSelection)) return;
      $mergeCells(lexicalSelection.getNodes().filter($isTableCellNode));
    });
  }

  function handleSplitCell() {
    editor()?.update(() => $unmergeCell());
  }

  createEffect(() => {
    const editor_ = editor();
    if (editor_ !== undefined) {
      cleanups.push(editorFocusSignal(editor_, setEditorHasFocus));
      if (props.withinPopup) {
        setTextStyle(readTextStyle(editor_));
        cleanups.push(
          editor_.registerUpdateListener(() => {
            setTextStyle(readTextStyle(editor_));
          })
        );
      }
      cleanups.push(
        editor_.registerCommand(
          FOCUS_COMMAND,
          () => {
            setLastFocusedEditor(editor_);
            return false;
          },
          COMMAND_PRIORITY_LOW
        )
      );
    }
    const titleEditor_ = titleEditor();
    if (titleEditor_ !== undefined) {
      cleanups.push(editorFocusSignal(titleEditor_, setTitleEditorHasFocus));
      cleanups.push(
        titleEditor_.registerCommand(
          FOCUS_COMMAND,
          () => {
            setLastFocusedEditor(titleEditor_);
            return false;
          },
          COMMAND_PRIORITY_LOW
        )
      );
    }
  });

  onCleanup(() => {
    cleanups.forEach((cleanup) => cleanup());
  });

  function inlineFormat(format: TextFormatType): void {
    if (
      editorHasFocus() ||
      lastFocusedEditor() === editor() ||
      props.withinPopup
    ) {
      editor()?.dispatchCommand(FORMAT_TEXT_COMMAND, format);
    }
  }

  function nodeFormat(transform: NodeTransformType): void {
    if (
      editorHasFocus() ||
      lastFocusedEditor() === editor() ||
      props.withinPopup
    ) {
      const isActive = selection()?.elementsInRange?.has(transform);
      // If the node type is already active, transform to paragraph (normal text)
      const targetTransform = isActive ? 'paragraph' : transform;
      editor()?.dispatchCommand(NODE_TRANSFORM, targetTransform);
    }
  }

  const handleInsertComment = () => {
    const created = editor()?.dispatchCommand(
      CREATE_DRAFT_COMMENT_COMMAND,
      undefined
    );
    if (!created) {
      toast.failure('Please highlight text to comment.');
    }
  };
  const InlineFormats: InlineFormat[] = [
    'bold',
    'italic',
    'underline',
    'strikethrough',
    'highlight',
  ];

  const MainFormatOptions: ElementName[] = [
    'heading1',
    'heading2',
    'heading3',
    'paragraph',
    'code',
    'quote',
    'list-bullet',
    'list-number',
    'list-check',
  ];

  const FormatDropDown = (props: { buttonIsDisabled: Accessor<boolean> }) => {
    const [menuOpen, setMenuOpen] = createSignal(false);
    const isActive = () =>
      hasActiveInlineFormat(selection(), InlineFormats) ||
      hasActiveElementFormat(selection(), MainFormatOptions);
    return (
      <Dropdown open={menuOpen()} onOpenChange={setMenuOpen}>
        <Dropdown.Trigger
          variant="ghost"
          class={
            isActive()
              ? 'bg-button-tertiary-pressed text-ink not-touch:not-data-disabled:hover:bg-button-tertiary-pressed'
              : undefined
          }
          size={buttonSize()}
          tooltip="Text Styles"
          disabled={buttonIsDisabled()}
          tabIndex={-1}
        >
          <TextAA class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        </Dropdown.Trigger>
        <Dropdown.Content
          onCloseAutoFocus={() => {
            lastFocusedEditor()?.focus();
          }}
        >
          <Dropdown.Group>
            <div class="w-full flex gap-1 justify-center items-center">
              <For each={InlineFormats}>
                {(format) => (
                  <InlineFormatButton
                    format={format}
                    selection={selection}
                    onClick={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      inlineFormat(format);
                      setMenuOpen(false);
                    }}
                    buttonIsDisabled={buttonIsDisabled}
                  />
                )}
              </For>
            </div>
          </Dropdown.Group>
          <Dropdown.Group>
            <For each={MainFormatOptions}>
              {(format) => (
                <ElementFormatMenuItem
                  format={format}
                  selection={selection}
                  onClick={() => {
                    nodeFormat(format);
                    setMenuOpen(false);
                  }}
                  useIcon={true}
                  buttonIsDisabled={props.buttonIsDisabled}
                />
              )}
            </For>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
    );
  };

  const InlineFormatPopDown = (props: {
    formats: InlineFormat[];
    buttonIsDisabled: Accessor<boolean>;
  }) => {
    const [menuOpen, setMenuOpen] = createSignal(false);
    const isActive = () => hasActiveInlineFormat(selection(), props.formats);
    return (
      <Dropdown open={menuOpen()} onOpenChange={setMenuOpen}>
        <Dropdown.Trigger
          variant="ghost"
          class={
            isActive()
              ? 'bg-button-tertiary-pressed text-ink not-touch:not-data-disabled:hover:bg-button-tertiary-pressed'
              : undefined
          }
          size={buttonSize()}
          tooltip="Text Styles"
          disabled={props.buttonIsDisabled()}
          tabIndex={-1}
        >
          <TextAA class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        </Dropdown.Trigger>
        <Show when={!props.buttonIsDisabled()}>
          <Dropdown.Content
            onCloseAutoFocus={() => {
              lastFocusedEditor()?.focus();
            }}
          >
            <Dropdown.Group>
              <div class="w-full flex gap-1 justify-center items-center">
                <For each={props.formats}>
                  {(format) => (
                    <InlineFormatButton
                      format={format}
                      selection={selection}
                      onClick={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        inlineFormat(format);
                        setMenuOpen(false);
                      }}
                      buttonIsDisabled={buttonIsDisabled}
                    />
                  )}
                </For>
              </div>
            </Dropdown.Group>
          </Dropdown.Content>
        </Show>
      </Dropdown>
    );
  };

  // Text formatting dropdown for more options
  const InlineFormatMenu = (props: {
    excludes?: InlineFormat[];
    icon?: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
    label?: string;
    buttonIsDisabled: Accessor<boolean>;
  }) => (
    <Dropdown>
      <Dropdown.Trigger
        variant="ghost"
        class={
          hasActiveInlineFormat(
            selection(),
            (Object.keys(InlineIcons) as InlineFormat[]).filter(
              (format) => !props.excludes?.includes(format)
            )
          )
            ? 'bg-button-tertiary-pressed text-ink not-touch:not-data-disabled:hover:bg-button-tertiary-pressed'
            : undefined
        }
        size={buttonSize()}
        tooltip={props.label ?? 'More Formats'}
        disabled={buttonIsDisabled()}
        tabIndex={-1}
      >
        <Dynamic component={props.icon ?? ThreeDots} />
      </Dropdown.Trigger>
      <Show when={!buttonIsDisabled()}>
        <Dropdown.Content
          onCloseAutoFocus={() => {
            lastFocusedEditor()?.focus();
          }}
        >
          <Dropdown.Group>
            <For each={Object.keys(InlineIcons)}>
              {(format) => (
                <Show when={!props.excludes?.includes(format as InlineFormat)}>
                  <InlineFormatMenuItem
                    format={format as InlineFormat}
                    selection={selection}
                    onClick={() => {
                      inlineFormat(format as InlineFormat);
                    }}
                    buttonIsDisabled={buttonIsDisabled}
                  />
                </Show>
              )}
            </For>
          </Dropdown.Group>
        </Dropdown.Content>
      </Show>
    </Dropdown>
  );

  const ElementFormatMenu = (props: {
    elements: ElementName[];
    icon?: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
    label?: string;
    buttonIsDisabled: Accessor<boolean>;
  }) => (
    <Dropdown>
      <Dropdown.Trigger
        variant="ghost"
        class={
          hasActiveElementFormat(selection(), props.elements)
            ? 'bg-button-tertiary-pressed text-ink not-touch:not-data-disabled:hover:bg-button-tertiary-pressed'
            : undefined
        }
        size={buttonSize()}
        tooltip={props.label ?? 'More Formats'}
        disabled={buttonIsDisabled()}
        tabIndex={-1}
      >
        <Dynamic component={props.icon ?? ThreeDots} />
      </Dropdown.Trigger>
      <Show when={!buttonIsDisabled()}>
        <Dropdown.Content
          onCloseAutoFocus={() => {
            lastFocusedEditor()?.focus();
          }}
        >
          <Dropdown.Group>
            <For each={props.elements}>
              {(format) => (
                <ElementFormatMenuItem
                  format={format}
                  selection={selection}
                  onClick={() => {
                    nodeFormat(format);
                  }}
                  useIcon={true}
                  buttonIsDisabled={buttonIsDisabled}
                />
              )}
            </For>
          </Dropdown.Group>
        </Dropdown.Content>
      </Show>
    </Dropdown>
  );

  const FullWithElementButtons: ElementName[] = [
    'heading1',
    'heading2',
    'heading3',
    'list-bullet',
    'list-number',
    'list-check',
    'code',
    'quote',
  ];

  // Underline, Strikethrough and Code sit in the selection toolbar unless
  // its column is narrow; then they join the overflow, ahead of the rest.
  const PromotedInlineFormats: InlineFormat[] = [
    'underline',
    'strikethrough',
    'code',
  ];
  const OverflowInlineFormats: InlineFormat[] = ['superscript', 'subscript'];
  const overflowFormats = (compact: boolean) =>
    compact
      ? [...PromotedInlineFormats, ...OverflowInlineFormats]
      : OverflowInlineFormats;
  const PopupOverflowMenu = (overflowProps: {
    compact: boolean;
    focus: MenuFocus;
  }) => (
    <Dropdown modal={false}>
      <Dropdown.Trigger
        variant="ghost"
        size={buttonSize()}
        class={
          hasActiveInlineFormat(
            selection(),
            overflowFormats(overflowProps.compact)
          )
            ? 'bg-button-tertiary-pressed text-ink not-touch:not-data-disabled:hover:bg-button-tertiary-pressed'
            : undefined
        }
        aria-label="More"
        tooltip="More"
      >
        <DotsThreeLarge class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
      </Dropdown.Trigger>
      <Dropdown.Content
        class="max-h-(--kb-popper-content-available-height) overflow-y-auto"
        {...overflowProps.focus}
      >
        <Show when={!buttonIsDisabled()}>
          <Dropdown.Group>
            <For each={overflowFormats(overflowProps.compact)}>
              {(format) => (
                <InlineFormatMenuItem
                  format={format}
                  selection={selection}
                  onClick={() => inlineFormat(format)}
                  buttonIsDisabled={buttonIsDisabled}
                />
              )}
            </For>
          </Dropdown.Group>
        </Show>
        <Dropdown.Group>
          <Show when={props.onCopyLink}>
            {(onCopyLink) => (
              <Dropdown.Item onSelect={() => onCopyLink()()}>
                <SnippetLinkIcon class="size-4 shrink-0" />
                <span class="flex-1 truncate">Copy link to snippet</span>
              </Dropdown.Item>
            )}
          </Show>
          <Show when={!buttonIsDisabled()}>
            <Dropdown.Item
              onSelect={() =>
                editor()?.dispatchCommand(CLEAR_FORMATTING_COMMAND, undefined)
              }
            >
              <Eraser class="size-4 shrink-0" />
              <span class="flex-1 truncate">Clear formatting</span>
            </Dropdown.Item>
          </Show>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );

  // A single "Text" trigger that opens the block-level style menu
  // (paragraph, headings, lists, code, quote), used by the selection popup.
  // Reflects the selected block when the selection is a single block type.
  const TextBlockDropdown = (dropdownProps: { focus: MenuFocus }) => {
    const [textMenuOpen, setTextMenuOpen] = createSignal(false);
    const blockFormats: ElementName[] = [
      'paragraph',
      'heading1',
      'heading2',
      'heading3',
      'heading4',
      'list-bullet',
      'list-number',
      'list-check',
      'code',
      'quote',
    ];
    const currentBlockLabel = () => {
      const active = blockFormats.filter((format) =>
        isElementFormatActive(selection(), format)
      );
      return active.length === 1
        ? (NodeMenuOptions[active[0]]?.label ?? 'Text')
        : 'Text';
    };
    return (
      <Dropdown
        modal={false}
        open={textMenuOpen()}
        onOpenChange={setTextMenuOpen}
      >
        <Dropdown.Trigger
          variant="ghost"
          size="sm"
          class="gap-0.5 px-1.5"
          tooltip="Text style"
          disabled={buttonIsDisabled()}
          tabIndex={-1}
        >
          {currentBlockLabel()}
          <CaretDown class="size-3" />
        </Dropdown.Trigger>
        <Show when={!buttonIsDisabled()}>
          <Dropdown.Content
            class="max-h-(--kb-popper-content-available-height) overflow-y-auto"
            {...dropdownProps.focus}
          >
            <Dropdown.Group>
              <For each={blockFormats}>
                {(format) => (
                  <ElementFormatMenuItem
                    format={format}
                    selection={selection}
                    onClick={() => {
                      nodeFormat(format);
                      setTextMenuOpen(false);
                    }}
                    useIcon={true}
                    useStyle={false}
                    buttonIsDisabled={buttonIsDisabled}
                  />
                )}
              </For>
            </Dropdown.Group>
          </Dropdown.Content>
        </Show>
      </Dropdown>
    );
  };

  if (props.withinPopup) {
    const compact = createCompactToolbar(editor, selection);
    // A menu closed by a pick or Esc returns focus to the editor, not to its
    // trigger, even when the toolbar mounted after the editor took focus. A
    // press outside leaves focus on whatever was pressed; the menus are not
    // modal, so that press reaches its target.
    let closedOutside = false;
    const menuFocus: MenuFocus = {
      onPointerDownOutside: () => {
        closedOutside = true;
      },
      // A pick that splits the selected text moves the native selection,
      // and with it focus, into the editor. Like a modal menu, keep focus on
      // the item so the menu stays open and keeps its keys.
      onFocusOutside: (event) => {
        const root = (lastFocusedEditor() ?? editor())?.getRootElement();
        const { target, relatedTarget } = event.detail.originalEvent;
        if (!(target instanceof Node) || !root?.contains(target)) return;
        event.preventDefault();
        if (relatedTarget instanceof HTMLElement) relatedTarget.focus();
      },
      onCloseAutoFocus: (event) => {
        event.preventDefault();
        const pressedOutside = closedOutside;
        closedOutside = false;
        if (pressedOutside || focusMovedAway()) return;
        (lastFocusedEditor() ?? editor())?.focus();
      },
    };
    const InlineButton = (buttonProps: { format: InlineFormat }) => (
      <InlineFormatButton
        format={buttonProps.format}
        selection={selection}
        onClick={(e) => {
          e.preventDefault();
          e.stopPropagation();
          inlineFormat(buttonProps.format);
        }}
        buttonIsDisabled={buttonIsDisabled}
        size={buttonSize()}
      />
    );
    return (
      <div class="flex h-full items-center gap-0.5">
        <TextBlockDropdown focus={menuFocus} />
        {props.blockActions}
        <Show when={selection()?.onMergableCells}>
          <Button
            variant="ghost"
            size={buttonSize()}
            aria-label="Merge cells"
            tooltip="Merge cells"
            onClick={handleMergeCells}
            disabled={buttonIsDisabled()}
          >
            <CornersIn class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
          </Button>
        </Show>
        <Show when={selection()?.onSplittableCells}>
          <Button
            variant="ghost"
            size={buttonSize()}
            aria-label="Split cell"
            tooltip="Split cell"
            onClick={handleSplitCell}
            disabled={buttonIsDisabled()}
          >
            <CornersOut class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
          </Button>
        </Show>
        <Toolbar.Divider />
        <InlineButton format="bold" />
        <InlineButton format="italic" />
        <Show when={!compact()}>
          <For each={PromotedInlineFormats}>
            {(format) => <InlineButton format={format} />}
          </For>
        </Show>
        <Toolbar.Divider />
        <ColorMenu
          editor={editor()}
          state={textStyle()}
          disabled={buttonIsDisabled()}
          focus={menuFocus}
          compact={compact()}
        />
        <AlignMenu
          editor={editor()}
          state={textStyle()}
          disabled={buttonIsDisabled()}
          focus={menuFocus}
          compact={compact()}
        />
        <Toolbar.Divider />
        <Button
          variant="ghost"
          size={buttonSize()}
          aria-label={selection()?.hasLinks ? 'Remove link' : 'Insert link'}
          onPointerDown={(e: PointerEvent) => e.preventDefault()}
          onClick={(e) => {
            if (!selection()?.hasLinks && props.onRequestLink) {
              e.preventDefault();
              e.stopPropagation();
              props.onRequestLink();
            } else {
              handleLink(e);
            }
          }}
          tooltip={selection()?.hasLinks ? 'Remove link' : 'Insert link'}
          disabled={buttonIsDisabled()}
        >
          <Dynamic
            component={selection()?.hasLinks ? BrokenLinkIcon : LinkIcon}
            class="size-4"
          />
        </Button>
        {props.commentButton}
        <Toolbar.Divider />
        <PopupOverflowMenu compact={compact()} focus={menuFocus} />
      </div>
    );
  } else {
    return (
      <>
        <Show when={canEdit()}>
          {/* ------------ Full width breakpoint ----------- */}
          <div class="hidden @4xl:flex h-full flex-nowrap">
            <div class="flex h-full gap-1">
              <For each={FullWithElementButtons}>
                {(format) => (
                  <ElementFormatButton
                    format={format}
                    selection={selection}
                    onClick={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      nodeFormat(format);
                    }}
                    buttonIsDisabled={buttonIsDisabled}
                  />
                )}
              </For>
              {/* <IconButton */}
              {/*   icon={TextSlash} */}
              {/*   theme="clear" */}
              {/*   tooltip={{ label: 'Clear Formatting' }} */}
              {/*   onClick={(e) => { */}
              {/*     e.preventDefault(); */}
              {/*     e.stopPropagation(); */}
              {/*     nodeFormat('paragraph'); */}
              {/*   }} */}
              {/* /> */}
            </div>
            <VerticalBar />
            <div class="flex h-full gap-1">
              <For each={['bold', 'italic', 'underline']}>
                {(format) => (
                  <InlineFormatButton
                    format={format as InlineFormat}
                    selection={selection}
                    onClick={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      inlineFormat(format as InlineFormat);
                    }}
                    buttonIsDisabled={buttonIsDisabled}
                  />
                )}
              </For>
              <InlineFormatMenu
                excludes={['bold', 'italic', 'underline']}
                buttonIsDisabled={buttonIsDisabled}
              />
            </div>
          </div>

          {/* ------------ Medium width breakpoint ----------- */}
          <div class="hidden @xl:flex @4xl:hidden h-full">
            <div class="flex h-full gap-1">
              <ElementFormatMenu
                elements={['heading1', 'heading2', 'heading3']}
                icon={TextH}
                label="Headings"
                buttonIsDisabled={buttonIsDisabled}
              />
              <ElementFormatMenu
                elements={['list-bullet', 'list-number', 'list-check']}
                icon={ListBullets}
                label="Lists"
                buttonIsDisabled={buttonIsDisabled}
              />
              <ElementFormatButton
                format="code"
                selection={selection}
                onClick={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  nodeFormat('code');
                }}
                buttonIsDisabled={buttonIsDisabled}
              />
              {/* <IconButton */}
              {/*   icon={TextSlash} */}
              {/*   theme="clear" */}
              {/*   tooltip={{ label: 'Clear Formatting' }} */}
              {/*   onClick={(e) => { */}
              {/*     e.preventDefault(); */}
              {/*     e.stopPropagation(); */}
              {/*     nodeFormat('paragraph'); */}
              {/*   }} */}
              {/* /> */}
            </div>
            <VerticalBar />
            <InlineFormatPopDown
              formats={[
                'bold',
                'italic',
                'underline',
                'strikethrough',
                'code',
                'superscript',
                'subscript',
              ]}
              buttonIsDisabled={buttonIsDisabled}
            />
          </div>

          {/* ------------ Small/mobile breakpoint ----------- */}
          <div class="flex h-full @xl:hidden">
            <FormatDropDown buttonIsDisabled={buttonIsDisabled} />
          </div>
          <VerticalBar />

          {/* ------------ Visible at all breakpoints ----------- */}
          <div class="flex gap-1 h-full">
            <Button
              variant="ghost"
              size="icon-sm"
              onPointerDown={(e: PointerEvent) => e.preventDefault()}
              onClick={handleLink}
              tooltip={selection()?.hasLinks ? 'Remove Link' : 'Insert Link'}
              disabled={buttonIsDisabled()}
            >
              <Dynamic
                component={selection()?.hasLinks ? BrokenLinkIcon : LinkIcon}
                class="size-4"
              />
            </Button>
            <MediaSelector buttonIsDisabled={buttonIsDisabled} />
            <Show when={ENABLE_MARKDOWN_COMMENTS}>
              <CommentButton
                onClick={handleInsertComment}
                disabled={commentButtonIsDisabled()}
              />
            </Show>
            <VerticalBar />
            <Dropdown
              open={moreOptionsOpen()}
              onOpenChange={setMoreOptionsOpen}
            >
              <Dropdown.Trigger
                variant="ghost"
                size="icon-sm"
                tooltip="More"
                disabled={buttonIsDisabled()}
                tabIndex={-1}
              >
                <PlusSquare class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
              </Dropdown.Trigger>
              <Show when={!buttonIsDisabled()}>
                <Dropdown.Content
                  onCloseAutoFocus={() => {
                    lastFocusedEditor()?.focus();
                  }}
                >
                  <Dropdown.Group>
                    <Dropdown.Item
                      onSelect={() => {
                        setMoreOptionsOpen(false);
                        nodeFormat('quote');
                      }}
                      disabled={buttonIsDisabled()}
                    >
                      <Quote class="size-4 shrink-0" />
                      <span class="flex-1 truncate">Block Quote</span>
                    </Dropdown.Item>
                  </Dropdown.Group>
                  <Dropdown.Group>
                    <Dropdown.Item
                      onSelect={() => {
                        setMoreOptionsOpen(false);
                        editor()?.dispatchCommand(
                          INSERT_HORIZONTAL_RULE_COMMAND,
                          undefined
                        );
                      }}
                      disabled={buttonIsDisabled()}
                    >
                      <Minus class="size-4 shrink-0" />
                      <span class="flex-1 truncate">Divider</span>
                    </Dropdown.Item>
                    <Dropdown.Item
                      onSelect={() => {
                        setMoreOptionsOpen(false);
                        handleInsertEquation();
                      }}
                      disabled={buttonIsDisabled()}
                    >
                      <MathIcon class="size-4 shrink-0" />
                      <span class="flex-1 truncate">Equation</span>
                    </Dropdown.Item>
                    <Dropdown.Sub>
                      <Dropdown.SubTrigger disabled={buttonIsDisabled()}>
                        <Grid class="size-4 shrink-0" />
                        <span class="flex-1 truncate">Table</span>
                        <CaretRight class="size-3.5" />
                      </Dropdown.SubTrigger>
                      <Dropdown.SubContent>
                        <Dropdown.Group>
                          <TableInsert
                            onMenuClose={() => setMoreOptionsOpen(false)}
                          />
                        </Dropdown.Group>
                      </Dropdown.SubContent>
                    </Dropdown.Sub>
                  </Dropdown.Group>
                </Dropdown.Content>
              </Show>
            </Dropdown>
          </div>

          {/* spacer before the AI button */}
          <div class="w-4"></div>
        </Show>
        <Show when={ENABLE_MARKDOWN_COMMENTS && canComment() && !canEdit()}>
          <CommentButton
            onClick={handleInsertComment}
            disabled={commentButtonIsDisabled()}
          />
        </Show>
      </>
    );
  }
}

// function ActionItem(props: {
//   text: string;
//   icon?: Component<any>;
//   onClick: () => void;
//   onClickNoBubble?: boolean;
//   shortcut?: string;
//   disabled?: boolean;
// }) {
//   return (
//     <MenuItem
//       text={props.text}
//       icon={props.icon}
//       onClick={props.onClick}
//       disabled={props.disabled}
//     />
//   );
// }

// function ActionItemWithShortcut(props: {
//   text: string;
//   icon?: Component<any>;
//   onClick: () => void;
//   onClickNoBubble?: boolean;
//   shortcut?: string;
//   disabled?: boolean;
// }) {
//   return (
//     <MenuItem
//       text={props.text}
//       icon={props.icon}
//       onClick={props.onClick}
//       disabled={props.disabled}
//     />
//   );
// }
