import { isDesktopPlatform } from '@core/util/platform';
import { getWebOrigin } from '@core/util/webOrigin';
import { desktopReturnPageUrl } from './desktop-return-page';

/**
 * The URL a flow in an external browser tab (Stripe checkout, the billing
 * portal) returns to, for an app router path with its query, such as
 * `/settings/usage?aiCreditsSuccess=true`. The web app and the mobile apps
 * return to that route under `/app` on the web origin (a universal link on
 * mobile). The desktop app runs the flow in the system browser, where its
 * webview origin doesn't resolve and an https link doesn't reopen it, so it
 * returns through the page that opens `macro:///<path>`.
 */
export function browserReturnUrl(
  appPath: string,
  desktop: boolean = isDesktopPlatform(),
  webOrigin: string = getWebOrigin()
): string {
  return desktop
    ? desktopReturnPageUrl(appPath, webOrigin)
    : `${webOrigin}/app${appPath}`;
}
