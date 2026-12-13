import { DatePicker } from '@core/component/DatePicker';
import {
  formatMentionLabel,
  formatRelativeDay,
  formatTooltipDate,
  parseMentionDate,
} from '@core/util/dateParser';
import ClockIcon from '@icon/system/regular/clock.svg';
import type { DateMentionDecoratorProps } from '@macro-inc/lexical-core';
import { $isDateMentionNode } from '@macro-inc/lexical-core';
import {
  $getNodeByKey,
  $getSelection,
  $isRangeSelection,
  COMMAND_PRIORITY_NORMAL,
  type EditorState,
  KEY_ENTER_COMMAND,
  KEY_ESCAPE_COMMAND,
} from 'lexical';
import { createMemo, createSignal, Show, useContext } from 'solid-js';
import { Portal } from 'solid-js/web';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import { floatWithElement } from '../../directive/floatWithElement';
import { autoRegister } from '../../plugins';
import { takeDatePickerOpen } from './date-picker-open';
import { MentionTooltip } from './MentionTooltip';

false && floatWithElement;

/** Where a collapsed caret rests, or undefined for any other selection. */
function caretPosition(state: EditorState): string | undefined {
  return state.read(() => {
    const selection = $getSelection();
    if (!$isRangeSelection(selection) || !selection.isCollapsed()) return;
    const { key, offset, type } = selection.anchor;
    return `${type}:${key}:${offset}`;
  });
}

export function DateMention(props: DateMentionDecoratorProps) {
  const lexicalWrapper = useContext(LexicalWrapperContext);
  const editor = lexicalWrapper?.editor;
  const selection = () => lexicalWrapper?.selection;

  const [datePickerOpen, setDatePickerOpen] = createSignal(false);
  const [hovered, setHovered] = createSignal(false);
  let mentionRef!: HTMLSpanElement;

  const displayFormat = createMemo(() =>
    formatMentionLabel(props.date, props.displayFormat)
  );

  const isSelectedAsNode = () => {
    const sel = selection();
    if (!sel) return false;
    return sel.type === 'node' && sel.nodeKeys.has(props.key);
  };

  const handleDateChange = (newDate: Date) => {
    const editor = lexicalWrapper?.editor;
    if (!editor) return;

    editor.update(() => {
      const node = $getNodeByKey(props.key);
      if ($isDateMentionNode(node)) {
        node.setDate(newDate.toISOString());
        node.setDisplayFormat(formatRelativeDay(newDate));
      }
    });

    insertedAt = undefined;
    setDatePickerOpen(false);
  };

  // A date inserted from the slash menu opens its picker. The picker stays up
  // while the caret rests where the insert left it; typing or moving it closes.
  let insertedAt: string | undefined;
  if (editor && takeDatePickerOpen(editor, props.key)) {
    insertedAt = caretPosition(editor.getEditorState());
    setDatePickerOpen(true);
  }

  if (editor) {
    autoRegister(
      editor.registerCommand(
        KEY_ENTER_COMMAND,
        () => {
          if (isSelectedAsNode()) {
            setDatePickerOpen(true);
            return true;
          }
          return false;
        },
        COMMAND_PRIORITY_NORMAL
      ),
      editor.registerCommand(
        KEY_ESCAPE_COMMAND,
        () => {
          if (!datePickerOpen()) return false;
          insertedAt = undefined;
          setDatePickerOpen(false);
          return true;
        },
        COMMAND_PRIORITY_NORMAL
      ),
      editor.registerUpdateListener(({ editorState }) => {
        if (isSelectedAsNode()) return;
        if (insertedAt && caretPosition(editorState) === insertedAt) return;
        insertedAt = undefined;
        setDatePickerOpen(false);
      })
    );
  }

  const currentDate = () => parseMentionDate(props.date);

  return (
    <>
      <span
        ref={mentionRef}
        class="relative p-0.5 rounded-md bg-accent/8 hover:bg-accent/20 focus:bg-accent/20 text-accent cursor-default"
        classList={{
          'bg-active': isSelectedAsNode(),
        }}
        onClick={() => setDatePickerOpen(true)}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
      >
        <span class="relative top-[0.125em] size-[1em] inline-flex mx-0.5">
          <ClockIcon class="size-full" />
        </span>
        <span
          data-date={props.date}
          data-display-format={displayFormat()}
          data-date-mention="true"
        >
          {displayFormat()}
        </span>
        <MentionTooltip show={isSelectedAsNode()} text="Edit" />
      </span>

      <Show when={hovered() && !datePickerOpen()}>
        <Portal>
          <div
            class="absolute select-none z-tool-tip bg-surface p-1.5 text-ink-muted text-xs wrap-break-word rounded-sm border border-edge-muted shadow-md shadow-[#000]/5"
            use:floatWithElement={{ element: () => mentionRef }}
          >
            {formatTooltipDate(parseMentionDate(props.date))}
          </div>
        </Portal>
      </Show>

      <Show when={datePickerOpen()}>
        <Portal>
          <DatePicker
            value={currentDate()}
            onChange={handleDateChange}
            onClose={() => {
              insertedAt = undefined;
              setDatePickerOpen(false);
            }}
            anchorRef={mentionRef}
          />
        </Portal>
      </Show>
    </>
  );
}
