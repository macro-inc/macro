import { ToggleSwitch } from '@ui';
import { Spinner } from '@ui/components/Spinner';
import { Show } from 'solid-js';
import {
  SettingsCard,
  SettingsRow,
  SettingsSection,
} from '../../settings/primitives';
import { useIsTeamAdmin, useTeamCrmConfig } from './use-crm';

function PersonalEmailsRow() {
  const isTeamAdmin = useIsTeamAdmin();
  const settings = useTeamCrmConfig();
  const excluded = () => settings.config().excludePersonalEmails ?? true;
  return (
    <SettingsRow
      label="Keep personal emails out"
      description={
        isTeamAdmin()
          ? 'Leave out people who email from gmail.com, outlook.com, and other personal providers. When off, they are added as people without a company.'
          : 'Leave out people who email from gmail.com, outlook.com, and other personal providers. Only team admins can change this.'
      }
    >
      <Show when={settings.update.isPending}>
        <Spinner size="sm" label="Saving" class="text-ink-muted" />
      </Show>
      <ToggleSwitch
        size="md"
        label="Keep personal emails out"
        labelClass="sr-only"
        checked={excluded()}
        disabled={
          !isTeamAdmin() || settings.isLoading() || settings.update.isPending
        }
        onChange={(next) =>
          settings.update.mutate({ excludePersonalEmails: next })
        }
      />
    </SettingsRow>
  );
}

/** Team controls over what email sync brings into the CRM. */
export function EmailSyncSection() {
  return (
    <SettingsSection title="Email sync">
      <SettingsCard>
        <PersonalEmailsRow />
      </SettingsCard>
    </SettingsSection>
  );
}
