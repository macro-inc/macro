import { t } from '@app/lib/i18n';
import { onElementConnect } from '@core/util/onElementConnect';
import CopyIcon from '@icon/system/regular/copy.svg';
import { Avatar, cn, Input, ToggleSwitch, Tooltip } from '@ui';
import { inputOutlineFocusClasses } from '@ui/components/Input';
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
  const teamIdentity = () => (
    <>
      <Avatar size="sm" shape="square">
        <Avatar.Fallback>
          {teamName().slice(0, 1).toUpperCase()}
        </Avatar.Fallback>
      </Avatar>
      <span class="min-w-0 truncate">{teamName()}</span>
    </>
  );
  return (
    <Show when={props.mode() !== null}>
      <div class="mb-4 flex min-w-0 shrink-0 items-center gap-3 mobile:flex-wrap">
        <div class="flex min-w-0 flex-1 items-center gap-2">
          <CopyIcon class="size-4 shrink-0 text-ink-muted" />
          <Input
            variant="bare"
            size="lg"
            ref={(input) =>
              onElementConnect(input, () => {
                if (props.mode() === 'new') input.focus();
              })
            }
            class={cn(
              'ph-no-capture truncate px-0 font-semibold',
              inputOutlineFocusClasses
            )}
            aria-label={props.labels?.name ?? t('create.taskTemplateName')}
            placeholder={
              props.labels?.placeholder ??
              t('create.taskTemplateNamePlaceholder')
            }
            autocomplete="off"
            data-1p-ignore
            value={props.name()}
            disabled={props.saving()}
            onInput={(event) => props.onNameChange(event.currentTarget.value)}
          />
        </div>
        <Show when={(props.mode() === 'new' && props.team()) || props.teamId()}>
          <div class="flex min-w-0 max-w-1/2 shrink-0 items-center mobile:max-w-full mobile:basis-full">
            <Show
              when={props.mode() === 'new'}
              fallback={
                <Tooltip
                  label={teamName()}
                  class="min-w-0 flex items-center gap-2 text-xs"
                >
                  {teamIdentity()}
                </Tooltip>
              }
            >
              <Show when={props.team()}>
                {(team) => (
                  <ToggleSwitch
                    checked={Boolean(props.teamId())}
                    onChange={(checked) =>
                      props.onTeamIdChange(checked ? team().id : null)
                    }
                    disabled={props.saving()}
                    label={
                      props.labels?.shareVisibility ??
                      t('create.taskTemplateShareVisibility')
                    }
                    labelClass="text-xs text-ink-muted font-normal whitespace-nowrap"
                  />
                )}
              </Show>
            </Show>
          </div>
        </Show>
      </div>
    </Show>
  );
}
