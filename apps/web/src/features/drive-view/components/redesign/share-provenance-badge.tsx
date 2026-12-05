import { t } from '@app/lib/i18n';
import HashIcon from '@icon/system/regular/hash.svg';
import UserIcon from '@icon/system/regular/user.svg';
import UsersThreeIcon from '@icon/system/regular/users-three.svg';
import { cn, Tooltip } from '@ui';
import { Match, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import {
  type DriveShareProvenance,
  type DriveShareProvenanceChip,
  driveShareProvenanceChip,
} from '../../core/drive-share-provenance';

function chipLabel(chip: DriveShareProvenanceChip): string {
  return match(chip)
    .with({ kind: 'direct' }, () => t('drive.sharedBadgeDirect'))
    .with({ kind: 'channel' }, ({ name }) => name)
    .with(
      { kind: 'team' },
      ({ name }) => name ?? t('drive.sharedBadgeTeamFallback')
    )
    .exhaustive();
}

function chipDescription(chip: DriveShareProvenanceChip): string {
  return match(chip)
    .with({ kind: 'direct' }, () => t('drive.sharedTooltipDirect'))
    .with({ kind: 'channel' }, ({ name }) =>
      t('drive.sharedTooltipChannel', { name })
    )
    .with({ kind: 'team' }, ({ name }) =>
      name
        ? t('drive.sharedTooltipTeam', { name })
        : t('drive.sharedTooltipTeamFallback')
    )
    .exhaustive();
}

/**
 * Compact badge communicating how a shared item reached the viewer:
 * - `Direct` receives a subtle accent tint for a personal share
 * - `#channel` / `Team` use a calm inset neutral treatment
 * - a direct message or group chat shows nothing (`driveShareProvenanceChip`)
 */
export function ShareProvenanceBadge(props: {
  provenance: DriveShareProvenance | undefined;
  fallbackShared?: boolean;
  compact?: boolean;
  class?: string;
}) {
  return (
    <Switch>
      <Match when={!props.provenance && props.fallbackShared}>
        <span
          class={cn(
            'shrink-0 rounded-full bg-inset px-1.5 py-0.5 text-[11px] text-ink-muted',
            props.class
          )}
        >
          {t('drive.sharedLabel')}
        </span>
      </Match>
      <Match when={driveShareProvenanceChip(props.provenance)}>
        {(chip) => (
          <Tooltip label={chipDescription(chip())}>
            <span
              data-share-provenance={chip().kind}
              class={cn(
                'inline-flex max-w-32 shrink-0 items-center gap-1 rounded-full px-1.5 py-0.5 text-[11px] leading-tight font-medium',
                chip().kind === 'direct'
                  ? 'bg-accent/12 text-accent'
                  : 'bg-inset text-ink-muted',
                props.compact && 'max-w-24 text-[10px]',
                props.class
              )}
            >
              <Switch>
                <Match when={chip().kind === 'direct'}>
                  <UserIcon class="size-2.5 shrink-0" aria-hidden="true" />
                </Match>
                <Match when={chip().kind === 'channel'}>
                  <HashIcon class="size-2.5 shrink-0" aria-hidden="true" />
                </Match>
                <Match when={chip().kind === 'team'}>
                  <UsersThreeIcon
                    class="size-2.5 shrink-0"
                    aria-hidden="true"
                  />
                </Match>
              </Switch>
              <span class="truncate">{chipLabel(chip())}</span>
            </span>
          </Tooltip>
        )}
      </Match>
    </Switch>
  );
}
