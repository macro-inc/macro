/**
 * Home's path. Where the app opens is the default page, the top item of the
 * sidebar: `defaultPage()` in `@components/app/sidebar-next/default-page`.
 */
export const DEFAULT_ROUTE = '/home';

/**
 * Where an authenticated touch launch opens (`BasePath`), in place of the
 * default page. The touch dock has no Home button: its bell opens
 * Notifications, so the app opens there rather than on Home's lists.
 */
export const TOUCH_LAUNCH_ROUTE = '/notifications';
