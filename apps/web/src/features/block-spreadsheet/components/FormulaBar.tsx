import Check from '@icon/system/regular/check.svg';
import FunctionIcon from '@icon/system/regular/function.svg';
import X from '@icon/system/regular/x.svg';
import { Button } from '@ui/components/Button';
import { Show } from 'solid-js';
import type { SpreadsheetMentions } from '../context/spreadsheet-mentions';
import type { TableReferences } from '../core/formula-completion';
import type {
  FormulaReferenceSpan,
  FormulaTextSelection,
} from '../core/formula-reference';
import type { CompleteFormula } from '../primitives/create-formula-assistance';
import { createTouchPress } from '../primitives/create-touch-press';
import { FormulaInput } from './FormulaInput';

export function FormulaBar(props: {
  mentions?: SpreadsheetMentions;
  address: string;
  value: string;
  readonly: boolean;
  editing?: boolean;
  complete: CompleteFormula;
  tableReferences?: () => TableReferences | undefined;
  selectionRequest?: FormulaTextSelection;
  references?: FormulaReferenceSpan[];
  pickingReference?: boolean;
  onSelectionChange?: (start: number, end: number) => void;
  onNavigate: (address: string) => void;
  onEdit: () => void;
  onInput: (value: string) => void;
  onCommit: () => void;
  onCancel: () => void;
  onReturnToGrid: () => void;
}) {
  const commitPress = createTouchPress(
    () => {
      props.onCommit();
      props.onReturnToGrid();
    },
    () => props.readonly || !props.editing
  );
  const cancelPress = createTouchPress(
    () => {
      props.onCancel();
      props.onReturnToGrid();
    },
    () => props.readonly || !props.editing
  );
  return (
    <div class="flex h-7 shrink-0 items-center border-b border-edge-muted font-sans text-[13px] touch:h-[44px]">
      <input
        aria-label="Go to cell"
        class="h-full w-24 shrink-0 border-r border-edge-muted bg-transparent px-3 font-sans text-ink outline-none focus:bg-accent-bg touch:w-18 touch:px-2 touch:text-[max(16px,1rem)]"
        autocapitalize="off"
        autocorrect="off"
        spellcheck={false}
        enterkeyhint="go"
        value={props.address}
        onFocus={(event) => event.currentTarget.select()}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === 'Enter') {
            event.preventDefault();
            props.onNavigate(event.currentTarget.value);
            event.currentTarget.value = props.address;
          } else if (event.key === 'Escape') {
            event.preventDefault();
            event.currentTarget.value = props.address;
            props.onReturnToGrid();
          }
        }}
        onBlur={(event) => {
          event.currentTarget.value = props.address;
        }}
      />
      <FunctionIcon class="mx-2 size-3.5 shrink-0 text-ink-subtle" />
      <FormulaInput
        mentions={props.mentions}
        label="Formula bar"
        complete={props.complete}
        tableReferences={props.tableReferences}
        selectionRequest={props.selectionRequest}
        references={props.references}
        pickingReference={props.pickingReference}
        onSelectionChange={props.onSelectionChange}
        placeholder={
          props.readonly
            ? 'Select a cell to inspect its value'
            : 'Enter a value or formula, like =SUM(A1:A10)'
        }
        readonly={props.readonly}
        class="h-full min-w-0 flex-1 resize-none overflow-hidden bg-transparent py-1 pr-3 font-sans text-[13px] leading-[18px] text-ink outline-none placeholder:text-ink-placeholder touch:py-[12px] touch:pr-1 touch:text-[max(16px,1rem)] touch:leading-[20px]"
        value={props.value}
        onFocus={props.onEdit}
        onInput={props.onInput}
        onBlur={props.onCommit}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.isComposing) return;
          if (event.key === 'Enter' && !event.altKey) {
            event.preventDefault();
            props.onCommit();
            (event.currentTarget as HTMLTextAreaElement).blur();
            props.onReturnToGrid();
          } else if (event.key === 'Escape') {
            event.preventDefault();
            props.onCancel();
            (event.currentTarget as HTMLTextAreaElement).blur();
            props.onReturnToGrid();
          }
        }}
      />
      <Show when={props.editing && !props.readonly}>
        <div
          class="hidden shrink-0 items-center touch:flex"
          onPointerDown={(event) => event.preventDefault()}
          onMouseDown={(event) => event.preventDefault()}
        >
          <Button
            variant="ghost"
            aria-label="Cancel edit"
            tooltip="Cancel edit"
            {...cancelPress}
            size="icon-sm"
            class="size-[44px]"
          >
            <X class="size-5" />
          </Button>
          <Button
            aria-label="Apply edit"
            tooltip="Apply edit"
            {...commitPress}
            size="icon-sm"
            variant="primary"
            class="size-[44px]"
          >
            <Check class="size-5" />
          </Button>
        </div>
      </Show>
    </div>
  );
}
