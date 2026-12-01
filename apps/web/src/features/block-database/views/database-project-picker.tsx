import { EditorPopover } from '@property/editors/popover/EditorPopover';
import { Dropdown } from '@ui/components/Dropdown';
import type { DatabaseMentionPickerProps } from '../../database/components/grid-cell';
import { ProjectSelector } from './shared/project-selector';

/** A Projects cell's picker on desktop: a popover at the cell. */
export function DatabaseProjectPicker(props: DatabaseMentionPickerProps) {
  return (
    <Dropdown
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      getAnchorRect={() => props.anchor?.getBoundingClientRect()}
      placement="bottom-start"
      fitViewport
    >
      <EditorPopover onClose={() => props.onClose()} mount={props.mount}>
        <ProjectSelector {...props} fillHeight={false} />
      </EditorPopover>
    </Dropdown>
  );
}
