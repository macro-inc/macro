import { t } from '@app/lib/i18n';
import type { EntityData } from '@entity';
import House from '@icon/system/regular/house.svg';
import { Dropdown } from '@ui';
import { Show } from 'solid-js';
import { makeHomeWidgetAction } from './shared/home-widget-action';

/**
 * Add to Home or Remove from Home, as an item of a desktop menu that isn't a
 * title menu (a database page's own); absent where Home widgets are off.
 */
export function HomeWidgetMenuItem(props: { entity: EntityData }) {
  const action = makeHomeWidgetAction();
  return (
    <Show when={action.canExecute(props.entity)}>
      <Dropdown.Item onSelect={() => action.execute(props.entity)}>
        <House class="size-4 shrink-0" />
        {action.isOnHome(props.entity)
          ? t('homeWidgets.remove')
          : t('homeWidgets.add')}
      </Dropdown.Item>
    </Show>
  );
}
