import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowsClockwise from '@icon/system/regular/arrows-clockwise.svg';
import ArrowsIn from '@icon/system/regular/arrows-in.svg';
import ArrowsOut from '@icon/system/regular/arrows-out.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import { Button, Dropdown } from '@ui';
import { Match, Switch } from 'solid-js';

/** Context-free actions shared by the narrow toolbar and the phone accessory. */
export function PrChangesActions() {
  const { model, review } = useChanges();
  const refresh = () => fireAndForget(model.refresh(), 'pr-changes-refresh');

  return (
    <Dropdown>
      <Dropdown.Trigger
        as={Button}
        size="icon-sm"
        variant="ghost"
        aria-label={t('prPage.diffControls')}
      >
        <DotsThree class="size-4 touch:size-5" />
      </Dropdown.Trigger>
      <Dropdown.Content>
        <Dropdown.Group>
          <Dropdown.Item onSelect={review.toggleAllCollapsed}>
            <Switch>
              <Match when={review.anyExpanded()}>
                <ArrowsIn class="size-4" />
              </Match>
              <Match when={!review.anyExpanded()}>
                <ArrowsOut class="size-4" />
              </Match>
            </Switch>
            {review.anyExpanded()
              ? t('prPage.collapseAll')
              : t('prPage.expandAll')}
          </Dropdown.Item>
          <Dropdown.Item disabled={model.refreshing()} onSelect={refresh}>
            <ArrowsClockwise class="size-4" />
            {t('prPage.refresh')}
          </Dropdown.Item>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
