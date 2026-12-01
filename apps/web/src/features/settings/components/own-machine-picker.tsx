import { t } from '@app/lib/i18n';
import type { TeammateHost } from '@service-auth/team-agents';
import { For } from 'solid-js';
import { hostStatusText } from '../core/teammate-host';
import { ChoiceRow } from '../primitives';

/**
 * The admin's paired computers; one that can't run an agent now shows
 * disabled with why.
 */
export function OwnMachinePicker(props: {
  hosts: readonly TeammateHost[];
  selected: string | undefined;
  onSelect: (harnessId: string) => void;
}) {
  return (
    <fieldset class="flex min-w-0 flex-col gap-2">
      <legend class="sr-only">{t('teamAgents.ownMachineLegend')}</legend>
      <For
        each={props.hosts}
        fallback={
          <p class="text-sm text-ink-muted">{t('teamAgents.noOwnMachines')}</p>
        }
      >
        {(host) => (
          <ChoiceRow
            name="macro-agent-own-machine"
            value={host.harnessId}
            checked={props.selected === host.harnessId}
            title={host.name}
            description={hostStatusText(host)}
            disabled={!host.eligibility.ok}
            onChange={() => props.onSelect(host.harnessId)}
          />
        )}
      </For>
    </fieldset>
  );
}
