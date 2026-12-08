import {
  usePageViewTracking,
  withAuth,
} from '@components/app/split-layout/split-router/app-route-shell';
import { NotificationsInbox } from './notifications-inbox';
import { NotificationsCalendarPane } from './views/notifications-calendar-pane';

/** A calendar notification's event, in the view's content area. */
export function NotificationsCalendarRouteView() {
  return <NotificationsCalendarPane />;
}

/** The unified Notifications view. */
export const NotificationsRouteView = withAuth(() => {
  usePageViewTracking('notifications');
  return <NotificationsInbox />;
});
