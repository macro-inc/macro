import CaretDown from '@icon/system/regular/caret-down.svg';
import FileArrowUp from '@icon/system/regular/file-arrow-up.svg';
import type { ButtonSize, ButtonVariant } from '@ui';
import { Dropdown } from '@ui';

/**
 * Pick a Claude slide deck or design canvas to bring in: its downloaded
 * project folder, or the zip it came as.
 */
export function ClaudeImportButton(props: {
  busy: boolean;
  onFiles: (files: File[]) => void;
  label?: string;
  variant?: ButtonVariant;
  size?: ButtonSize;
}) {
  let folderInput!: HTMLInputElement;
  let fileInput!: HTMLInputElement;
  const take = (input: HTMLInputElement) => {
    const files = Array.from(input.files ?? []);
    input.value = '';
    if (files.length) props.onFiles(files);
  };

  return (
    <>
      <input
        ref={(element) => {
          folderInput = element;
          element.setAttribute('webkitdirectory', '');
        }}
        type="file"
        multiple
        hidden
        aria-hidden="true"
        data-testid="claude-import-folder"
        onChange={(event) => take(event.currentTarget)}
      />
      <input
        ref={fileInput}
        type="file"
        multiple
        hidden
        aria-hidden="true"
        accept=".zip,.json,.html,.css,image/*"
        data-testid="claude-import-files"
        onChange={(event) => take(event.currentTarget)}
      />
      <Dropdown placement="bottom-start">
        <Dropdown.Trigger
          variant={props.variant ?? 'ghost'}
          size={props.size ?? 'sm'}
          disabled={props.busy}
          class="gap-1.5"
        >
          <FileArrowUp class="size-4" />
          <span>{props.busy ? 'Importing…' : (props.label ?? 'Import')}</span>
          <CaretDown class="size-3" />
        </Dropdown.Trigger>
        <Dropdown.Content class="min-w-56">
          <Dropdown.Group>
            <Dropdown.Item onSelect={() => folderInput.click()}>
              Project folder…
            </Dropdown.Item>
            <Dropdown.Item onSelect={() => fileInput.click()}>
              Zip or project files…
            </Dropdown.Item>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
    </>
  );
}
