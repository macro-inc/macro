import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';

/** Desktop toolbar button for adding an entry to a generic pipeline. */
export function PipelineAddEntryButton(props: {
  canEdit: boolean;
  onCreate: () => void;
}) {
  return (
    <Show when={props.canEdit}>
      <Button variant="secondary" onClick={() => props.onCreate()}>
        <PlusIcon class="size-4" />
        {t('crm.addEntry')}
      </Button>
    </Show>
  );
}
