import { t } from '@app/lib/i18n';
import { ToggleSwitch } from '@ui';
import { type Accessor, Show } from 'solid-js';

/** Template visibility is separate from the sharing default for created entities. */
export function TemplateOwnershipToggle(props: {
  mode: 'new' | 'editing';
  team: Accessor<{ id: string; name: string } | undefined>;
  teamId: Accessor<string | null>;
  saving: Accessor<boolean>;
  onChange(teamId: string | null): void;
}) {
  return (
    <Show when={props.team()}>
      {(team) => (
        <ToggleSwitch
          class="min-w-0 max-w-full"
          checked={Boolean(props.teamId())}
          disabled={props.saving() || props.mode !== 'new'}
          onChange={(shared) => {
            if (!props.saving() && props.mode === 'new')
              props.onChange(shared ? team().id : null);
          }}
          label={t('create.taskTemplateShareWithTeam', { name: team().name })}
          labelClass="min-w-0 truncate text-xs text-ink-muted font-normal"
        />
      )}
    </Show>
  );
}
