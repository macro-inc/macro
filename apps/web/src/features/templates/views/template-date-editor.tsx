import { useProperty } from '@property/core/context';
import { EditorPopover } from '@property/editors/popover/EditorPopover';
import { Show } from 'solid-js';
import type { TemplateDatePillProps } from '../components/template-date-pill';
import { TemplateDateEditorBody } from './shared/template-date-editor-body';

export function DesktopTemplateDateEditor(props: TemplateDatePillProps) {
  const context = useProperty();
  return (
    <Show when={context.editorOpen()}>
      <EditorPopover class="w-80 max-w-[calc(100vw-2rem)] max-h-[32rem]">
        <TemplateDateEditorBody {...props} />
      </EditorPopover>
    </Show>
  );
}
