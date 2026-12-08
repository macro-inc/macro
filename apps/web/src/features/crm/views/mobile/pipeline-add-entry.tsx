import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button } from '@ui';
import { Match, Switch } from 'solid-js';
import {
  CRM_SUBVIEW_FLOAT_PRIORITY,
  CrmMobileCreatePill,
} from '../../components/crm-mobile-create-pill';
import {
  type CrmAccessState,
  genericPipelineAddEntryMode,
} from '../../core/mobile-create';

/**
 * Touch generic pipeline entry creation: moves `Add entry` into the floating
 * `+ Entry` pill for members with allowed CRM access (suppressing empty when
 * read-only or while access is pending/errored), and keeps the toolbar button
 * for denied members on a shared pipeline so the app-wide `+ New` pill stays
 * untouched.
 */
export function MobilePipelineAddEntry(props: {
  canEdit: boolean;
  accessState: CrmAccessState;
  onCreate: () => void;
}) {
  const mode = () =>
    genericPipelineAddEntryMode({
      touch: true,
      accessState: props.accessState,
      canEdit: props.canEdit,
    });
  return (
    <Switch>
      <Match when={mode() === 'toolbar'}>
        <Button variant="secondary" onClick={() => props.onCreate()}>
          <PlusIcon class="size-4" />
          {t('crm.addEntry')}
        </Button>
      </Match>
      <Match when={mode() === 'floating'}>
        <CrmMobileCreatePill
          priority={CRM_SUBVIEW_FLOAT_PRIORITY}
          action={{
            label: t('mobile.entry'),
            ariaLabel: t('crm.addEntry'),
            onClick: () => props.onCreate(),
          }}
        />
      </Match>
      <Match when={mode() === 'suppress'}>
        <CrmMobileCreatePill priority={CRM_SUBVIEW_FLOAT_PRIORITY} />
      </Match>
    </Switch>
  );
}
