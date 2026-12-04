import { RangeUnavailableBanner } from '@app/features/calendar/components/RangeUnavailableBanner';
import { isMobile } from '@core/mobile/isMobile';
import type { ComponentProps } from 'solid-js';
import { SetupBanner } from './SetupStatus';
import { SyncStatus } from './SyncStatus';

/**
 * The banners above a calendar grid, before it on every device: a phone's
 * bottom bar floats over the end of the grid's column.
 */
export function CalendarGridBanners(props: {
  syncing: boolean;
  data: ComponentProps<typeof SetupBanner>['data'];
}) {
  return (
    <>
      <SyncStatus syncing={props.syncing} />
      <RangeUnavailableBanner fullWidth={isMobile()} />
      <SetupBanner data={props.data} fullWidth={isMobile()} />
    </>
  );
}
