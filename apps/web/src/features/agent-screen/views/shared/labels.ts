import { t } from '@app/lib/i18n';
import type { DriverLabel } from '../../components/status-pill';

/** "Scout's desktop". */
export function screenTitle(agentName: string): string {
  return t('agentScreen.desktopTitle', { name: agentName });
}

/**
 * What the agent does while someone drives, as the server says. A held
 * agent (`agentHeld`) keeps running and only waits to use the computer,
 * unless its runtime is too old to and it was frozen (`agentFrozen`); an
 * agent that isn't held is still working on the same desktop, and the
 * viewer says so rather than promise a pause. `short` is the phone's line,
 * where the driver needs only "You're driving".
 */
export function agentWhileDriven(
  server: { readonly agentHeld: boolean; readonly agentFrozen: boolean },
  drivingMe: boolean,
  agentName: string,
  short = false
): string {
  const name = { name: agentName };
  if (!server.agentHeld) return t('agentScreen.agentStillWorking', name);
  if (server.agentFrozen)
    return drivingMe
      ? t('agentScreen.agentPausedWhileYouDrive', name)
      : t('agentScreen.agentPaused', name);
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
