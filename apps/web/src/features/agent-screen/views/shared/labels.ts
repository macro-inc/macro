import { t } from '@app/lib/i18n';
import type { DriverLabel } from '../../components/status-pill';

/** "Scout's desktop", or "Computer" while (or when) nobody is known to own it. */
export function screenTitle(agentName: string): string {
  if (!agentName) return t('agentScreen.desktopTitleUnknown');
  return t('agentScreen.desktopTitle', { name: agentName });
}

/**
 * What the agent does while someone drives. When the server holds its
 * computer use (`agentHeld`), it keeps running and only waits to use the
 * computer; otherwise it is still working on the same desktop, and the
 * viewer says so rather than promise a wait. `short` is the phone's line,
 * where the driver needs only "You're driving".
 */
export function agentWhileDriven(
  agentHeld: boolean,
  drivingMe: boolean,
  agentName: string,
  short = false
): string {
  const name = { name: agentName };
  if (!agentHeld) return t('agentScreen.agentStillWorking', name);
  if (!drivingMe) return t('agentScreen.agentWaits', name);
  return short
    ? t('agentScreen.agentWaitsWhileYouDriveShort')
    : t('agentScreen.agentWaitsWhileYouDrive', name);
}

export function driverLabel(
  drivingMe: boolean,
  drivingElsewhere: boolean,
  driverName: string | undefined
): DriverLabel | undefined {
  if (drivingMe) return { kind: 'me' };
  if (drivingElsewhere) return { kind: 'meElsewhere' };
  if (driverName !== undefined) return { kind: 'other', name: driverName };
  return undefined;
}
