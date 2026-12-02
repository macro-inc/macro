import { t } from '@app/lib/i18n';
import { onElementConnect } from '@core/util/onElementConnect';
import LayoutIcon from '@icon/system/regular/layout.svg';
import { Input, ToggleSwitch } from '@ui';
import type { Accessor } from 'solid-js';
import { Show } from 'solid-js';

/** Template identity and immutable ownership, separate from template defaults. */
export function TemplateNameStrip(props: {
  mode: Accessor<'new' | 'editing' | null>;
  name: Accessor<string>;
  teamId: Accessor<string | null>;
  team: Accessor<{ id: string; name: string } | undefined>;
  saving: Accessor<boolean>;
  onNameChange(name: string): void;
  onTeamIdChange(teamId: string | null): void;
  labels?: Partial<{
    name: string;
    placeholder: string;
    shareVisibility: string;
    team: string;
  }>;
}) {
  const teamName = () =>
    props.team()?.name ?? props.labels?.team ?? t('create.taskTemplateTeam');
  const placeholder = () =>
    props.labels?.placeholder ?? t('create.taskTemplateNamePlaceholder');
  return (
    <Show when={props.mode() !== null}>
      <div class="flex min-w-0 flex-1 items-center gap-3 mobile:flex-wrap">
        <div class="flex min-w-0 flex-1 items-center gap-2">
          {/* Accent ink on its theme tint identifies templates without a new entity color. */}
          <span
            aria-hidden="true"
            class="grid size-8 shrink-0 place-items-center rounded-lg bg-accent-bg"
          >
            <LayoutIcon class="size-4 text-accent" />
          </span>
          <Input
            variant="bare"
            maxLength={120}
            size={Math.max(1, props.name().length || placeholder().length)}
            ref={(input) =>
              onElementConnect(input, () => {
                if (props.mode() === 'new') input.focus();
              })
            }
            class="ph-no-capture field-sizing-content w-auto max-w-full min-w-24 truncate rounded-none border-b px-0 text-base placeholder:text-base font-semibold hover:border-b-edge-muted focus:border-b-accent"
            aria-label={props.labels?.name ?? t('create.taskTemplateName')}
            placeholder={placeholder()}
            autocomplete="off"
            data-1p-ignore
            value={props.name()}
            disabled={props.saving()}
            onInput={(event) => props.onNameChange(event.currentTarget.value)}
          />
        </div>
        <Show when={props.team() || props.teamId()}>
          <div class="flex min-w-0 max-w-1/2 shrink-0 items-center mobile:max-w-full mobile:basis-full">
            <ToggleSwitch
              class="min-w-0 max-w-full"
              checked={Boolean(props.teamId())}
              onChange={(checked) => {
                const team = props.team();
                if (props.mode() === 'new' && team)
                  props.onTeamIdChange(checked ? team.id : null);
              }}
              disabled={props.saving() || props.mode() !== 'new'}
              label={
                props.labels?.shareVisibility ??
                t('create.taskTemplateShareWithTeam', { name: teamName() })
              }
              labelClass="min-w-0 truncate text-sm text-ink-muted font-normal"
            />
          </div>
        </Show>
      </div>
    </Show>
  );
}
