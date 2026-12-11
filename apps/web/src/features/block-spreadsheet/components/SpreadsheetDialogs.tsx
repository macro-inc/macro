import { OfficeFindReplaceBar } from '@core/component/OfficeFindReplaceBar';
import { Button } from '@ui/components/Button';
import { createEffect, createSignal, on, Show } from 'solid-js';
import type { FindOptions } from '../core/sheet-operations';
import { SpreadsheetDialog as Dialog } from './SpreadsheetDialog';

type SpreadsheetFindDialogProps = {
  open: boolean;
  onClose: () => void;
  onRestoreFocus?: () => void;
  query: string;
  onQuery: (value: string) => void;
  replacement: string;
  onReplacement: (value: string) => void;
  options: FindOptions;
  onOptions: (value: Partial<FindOptions>) => void;
  matchCount: number;
  matchIndex: number;
  readonly: boolean;
  notice: string;
  onFind: (backwards?: boolean) => void;
  onReplace: (all: boolean) => void;
};

/** Floating find-and-replace bar over the sheet grid. */
export function SpreadsheetFindDialog(props: SpreadsheetFindDialogProps) {
  const [replacing, setReplacing] = createSignal(false);

  createEffect(
    on(
      () => props.open,
      (open) => {
        if (!open) setReplacing(false);
      }
    )
  );

  const close = () => {
    props.onClose();
    props.onRestoreFocus?.();
  };

  const status = () => {
    if (!props.query) return '';
    if (!props.matchCount) return 'No results';
    const current = props.matchIndex >= 0 ? props.matchIndex + 1 : '–';
    return `${current}/${props.matchCount}`;
  };

  return (
    <Show when={props.open}>
      <OfficeFindReplaceBar
        floating
        query={props.query}
        onQueryChange={props.onQuery}
        replacement={props.replacement}
        onReplacementChange={props.onReplacement}
        status={status()}
        notice={props.notice || undefined}
        canNavigate={props.matchCount > 0}
        onPrev={() => props.onFind(true)}
        onNext={() => props.onFind()}
        onClose={close}
        canEdit={!props.readonly}
        replacing={replacing()}
        onToggleReplace={() => setReplacing((open) => !open)}
        canReplace={props.matchIndex >= 0}
        canReplaceAll={props.matchCount > 0}
        onReplace={() => props.onReplace(false)}
        onReplaceAll={() => props.onReplace(true)}
        ariaLabel="Find and replace"
        findPlaceholder="Find"
        findAriaLabel="Find in sheet"
        replacePlaceholder="Replace with"
        prevLabel="Previous match"
        nextLabel="Next match"
        closeLabel="Close find bar"
        replaceAllButtonLabel="All"
        options={
          <>
            <Button
              size="xs"
              variant="ghost"
              aria-pressed={props.options.matchCase}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() =>
                props.onOptions({ matchCase: !props.options.matchCase })
              }
            >
              Match case
            </Button>
            <Button
              size="xs"
              variant="ghost"
              aria-pressed={props.options.entireCell}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() =>
                props.onOptions({ entireCell: !props.options.entireCell })
              }
            >
              Entire cell
            </Button>
            <Button
              size="xs"
              variant="ghost"
              aria-pressed={props.options.formulas}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() =>
                props.onOptions({ formulas: !props.options.formulas })
              }
            >
              Formulas
            </Button>
          </>
        }
      />
    </Show>
  );
}

/** Confirms that moved cells replace values already at their destination. */
export function SpreadsheetMoveDialog(props: {
  open: boolean;
  onConfirm: () => void;
  onClose: () => void;
  onRestoreFocus?: () => void;
}) {
  return (
    <Dialog
      onRestoreFocus={props.onRestoreFocus}
      open={props.open}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      position="center"
      class="w-96"
    >
      <form
        class="p-5 text-ink"
        onKeyDown={(event) => event.stopPropagation()}
        onSubmit={(event) => {
          event.preventDefault();
          props.onConfirm();
        }}
      >
        <Dialog.Title class="mb-2 text-sm font-semibold">
          Replace cells?
        </Dialog.Title>
        <Dialog.Description class="mb-4 text-sm text-ink-muted">
          There are already values where you are moving these cells. Moving
          replaces them, and formulas that refer to them show #REF!. You can
          undo this change.
        </Dialog.Description>
        <div class="mt-5 flex justify-end gap-2">
          <Button
            variant="ghost"
            size="sm"
            type="button"
            onClick={props.onClose}
          >
            Cancel
          </Button>
          <Button size="sm" variant="secondary" type="submit">
            Replace
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
