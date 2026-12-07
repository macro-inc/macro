import Download from '@icon/system/regular/download-simple.svg';
import FileCsv from '@icon/system/regular/file-csv.svg';
import FileXls from '@icon/system/regular/file-xls.svg';
import Upload from '@icon/system/regular/upload-simple.svg';
import { Button } from '@ui/components/Button';
import { Dropdown } from '@ui/components/Dropdown';
import type { JSX, ParentProps } from 'solid-js';
import type { SpreadsheetCommand } from '../core/toolbar-types';

function ActionMenu(
  props: ParentProps<{
    label: string;
    icon: JSX.Element;
    disabled?: boolean;
    placement?: 'bottom-start' | 'top-end';
    onRestoreFocus?: () => void;
  }>
) {
  let dismissedByPointer = false;
  return (
    <Dropdown placement={props.placement ?? 'bottom-start'} modal={false}>
      <Dropdown.Trigger
        aria-label={props.label}
        tooltip={props.label}
        size="icon-sm"
        variant="ghost"
        disabled={props.disabled}
        class="h-7 w-7 min-h-7 min-w-7 shrink-0 p-1 text-ink-muted touch:h-[44px] touch:w-[44px] touch:min-h-[44px] touch:min-w-[44px]"
      >
        {props.icon}
      </Dropdown.Trigger>
      <Dropdown.Content
        class="min-w-56 max-h-[min(30rem,70dvh)] max-w-[calc(100vw-1rem)] overflow-y-auto overscroll-contain touch:text-[max(14px,0.875rem)] touch:[&_[role=menuitem]]:min-h-[44px] touch:[&_[role=menuitemcheckbox]]:min-h-[44px]"
        onPointerDownOutside={() => {
          dismissedByPointer = true;
        }}
        onCloseAutoFocus={(event) => {
          const preservePointerFocus = dismissedByPointer;
          dismissedByPointer = false;
          if (preservePointerFocus) return;
          if (!props.onRestoreFocus) return;
          event.preventDefault();
          queueMicrotask(() => props.onRestoreFocus?.());
        }}
      >
        {props.children}
      </Dropdown.Content>
    </Dropdown>
  );
}

export function SpreadsheetImportButton(props: {
  disabled?: boolean;
  onCommand: (command: SpreadsheetCommand) => void;
}) {
  return (
    <Button
      aria-label="Import"
      tooltip="Import"
      size="icon-sm"
      variant="ghost"
      disabled={props.disabled}
      class="h-7 w-7 min-h-7 min-w-7 shrink-0 p-1 text-ink-muted touch:h-[44px] touch:w-[44px] touch:min-h-[44px] touch:min-w-[44px]"
      onClick={() => props.onCommand('import')}
    >
      <Upload class="size-[18px]" />
    </Button>
  );
}

export function SpreadsheetFileMenu(props: {
  readonly: boolean;
  canExport: boolean;
  onCommand: (command: SpreadsheetCommand) => void;
  onRestoreFocus?: () => void;
}) {
  return (
    <ActionMenu
      label="Download"
      icon={<Download class="size-[18px]" />}
      placement="top-end"
      onRestoreFocus={props.onRestoreFocus}
    >
      <Dropdown.Group>
        <Dropdown.Item
          closeOnSelect
          disabled={!props.canExport}
          onSelect={() => props.onCommand('export-xlsx')}
        >
          <FileXls class="size-4" />
          Download as Excel (.xlsx)
        </Dropdown.Item>
        <Dropdown.Item
          closeOnSelect
          disabled={!props.canExport}
          onSelect={() => props.onCommand('export-csv')}
        >
          <FileCsv class="size-4" />
          Download as CSV
        </Dropdown.Item>
      </Dropdown.Group>
    </ActionMenu>
  );
}
