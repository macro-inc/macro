import { RangeUnavailableBanner } from '@app/features/calendar/components/RangeUnavailableBanner';
import { isMobile } from '@core/mobile/isMobile';
import type { ComponentProps, JSX } from 'solid-js';
import { SetupBanner } from './SetupStatus';
import { SyncStatus } from './SyncStatus';

/**
 * The calendar grid's column: its banners, then the grid, on every device. A
 * phone's bottom bar floats over the column's end.
 */
export function CalendarGridColumn(props: {
  syncing: boolean;
  data: ComponentProps<typeof SetupBanner>['data'];
  children: JSX.Element;
}) {
  return (
    <div class="flex min-w-0 min-h-0 flex-1 flex-col">
      <SyncStatus syncing={props.syncing} />
      <RangeUnavailableBanner fullWidth={isMobile()} />
      <SetupBanner data={props.data} fullWidth={isMobile()} />
      {props.children}
    </div>
  );
}
