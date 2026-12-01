import { t } from '@app/lib/i18n';
import type { TeammateHost } from '@service-auth/team-agents';
import { match } from 'ts-pattern';

/** Why a machine can't run an agent now, in a few words; `Ready` when it can. */
export function hostStatusText(
  host: Pick<TeammateHost, 'eligibility'>
): string {
  const { ok, reason, resource } = host.eligibility;
  if (ok) return t('teamAgents.hostReady');
  return (
    match(reason)
      .with('offline', () => t('teamAgents.hostOffline'))
      .with('notReported', () => t('teamAgents.hostNotReported'))
      .with('noEngine', () => t('teamAgents.hostNoEngine'))
      .with('engineUnreachable', () => t('teamAgents.hostEngineUnreachable'))
      .with('unsupportedPlatform', () =>
        t('teamAgents.hostUnsupportedPlatform')
      )
      .with('belowFloor', () =>
        match(resource)
          .with('cpus', () => t('teamAgents.hostBelowFloorCpus'))
          .with('memory', () => t('teamAgents.hostBelowFloorMemory'))
          .with('disk', () => t('teamAgents.hostBelowFloorDisk'))
          .otherwise(() => t('teamAgents.hostNotEligible'))
      )
      .with('innerSandboxUnavailable', () =>
        t('teamAgents.hostInnerSandboxUnavailable')
      )
      .with('networkIsolationUnavailable', () =>
        t('teamAgents.hostNetworkIsolationUnavailable')
      )
      // A reason a newer server sends still reads as not able to run it.
      .otherwise(() => t('teamAgents.hostNotEligible'))
  );
}

/**
 * The machine to start on: the one the admin chose while it can host, never
 * another in its place; with none chosen, the first that can.
 */
export function pickedHost(
  hosts: readonly Pick<TeammateHost, 'harnessId' | 'eligibility'>[],
  chosen: string | undefined
): string | undefined {
  const ready = hosts.filter((host) => host.eligibility.ok);
  if (chosen)
    return ready.some((host) => host.harnessId === chosen) ? chosen : undefined;
  return ready[0]?.harnessId;
}
