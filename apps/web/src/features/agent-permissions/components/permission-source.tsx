import { t } from '@app/lib/i18n';
import MacroLogo from '@icon/macro-logo.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import AgentIcon from '@icon/system/regular/sparkle.svg';
import { Avatar, Dropdown, Tabs } from '@ui';
import { For, type JSX, Show } from 'solid-js';
import { RichText } from './rich-text';
import { markedSegments } from './wording';

/** An agent another can follow, as the Agents page lists it. */
export type AgentChoice = {
  id: string;
  name: string;
  tag: string;
  /** "Team · In Macro · Sonnet 5.5 · All channels". */
  subtitle: string;
  avatarUrl?: string;
  macro?: boolean;
};

export type SourceMode = 'follow' | 'own';

/**
 * Design 08 / 08b: "Use another agent's permissions" or "Set my own
 * permissions". The follow side is rendered here (the followed agent and
 * "Set agent"); the own side is the caller's `children` (the table).
 */
export function PermissionSource(props: {
  mode: SourceMode;
  /** The followed agent, when following one. */
  followed: AgentChoice | undefined;
  /** Agents this one may follow. */
  candidates: readonly AgentChoice[];
  disabled?: boolean;
  onMode: (mode: SourceMode) => void;
  onFollow: (agentId: string) => void;
  /** What "Set my own permissions" shows. */
  children: JSX.Element;
}) {
  return (
    <div class="flex flex-col gap-3">
      <Tabs<SourceMode>
        aria-label={t('agentPermissions.permissionSource')}
        options={[
          { value: 'follow', label: t('agentPermissions.useAnother') },
          { value: 'own', label: t('agentPermissions.setOwn') },
        ]}
        value={props.mode}
        size="md"
        touch="segmented"
        disabled={props.disabled}
        class="self-start @max-[480px]:self-stretch"
        onChange={(mode) => {
          if (mode !== props.mode) props.onMode(mode);
        }}
      />
      <Show when={props.mode === 'follow'} fallback={props.children}>
        <p class="text-sm text-ink-muted">
          <Show
            when={props.followed}
            fallback={t('agentPermissions.pickAgentNote')}
          >
            {(followed) => (
              <RichText
                segments={markedSegments(
                  t('agentPermissions.followsNote', { tag: followed().tag })
                )}
              />
            )}
          </Show>
        </p>
        <div class="flex flex-col gap-3 border-t border-edge-muted pt-3">
          <span class="text-sm font-medium text-ink">
            {t('agentPermissions.useSameAs')}
          </span>
          <div class="flex flex-wrap items-center gap-3">
            <Show
              when={props.followed}
              fallback={
                <span class="min-w-0 flex-1 text-sm text-ink-muted">
                  {t('agentPermissions.chooseAgent')}
                </span>
              }
            >
              {(followed) => <AgentLine agent={followed()} />}
            </Show>
            <Dropdown>
              <Dropdown.Trigger
                variant="ghost"
                size="sm"
                disabled={props.disabled || props.candidates.length === 0}
              >
                {t('agentPermissions.setAgent')}
                <CaretDownIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
              </Dropdown.Trigger>
              <Dropdown.Content
                class="min-w-56 max-w-[min(22rem,calc(100vw-1rem))]"
                portalScope="local"
              >
                <Dropdown.Group>
                  <For each={props.candidates}>
                    {(agent) => (
                      <Dropdown.Item onSelect={() => props.onFollow(agent.id)}>
                        <ChoiceAvatar agent={agent} size="sm" />
                        <span class="min-w-0 flex-1 truncate">
                          {agent.name}
                        </span>
                        <span class="truncate text-xs text-ink-muted">
                          @{agent.tag}
                        </span>
                      </Dropdown.Item>
                    )}
                  </For>
                </Dropdown.Group>
              </Dropdown.Content>
            </Dropdown>
          </div>
        </div>
      </Show>
    </div>
  );
}

function AgentLine(props: { agent: AgentChoice }) {
  return (
    <div class="flex min-w-0 flex-1 items-center gap-3">
      <ChoiceAvatar agent={props.agent} size="lg" />
      <div class="flex min-w-0 flex-col">
        <div class="flex min-w-0 items-baseline gap-1.5">
          <span class="truncate text-sm font-medium text-ink">
            {props.agent.name}
          </span>
          <span class="truncate text-sm text-accent">@{props.agent.tag}</span>
        </div>
        <span class="truncate text-xs text-ink-muted">
          {props.agent.subtitle}
        </span>
      </div>
    </div>
  );
}

function iconSize(size: 'sm' | 'lg') {
  return size === 'lg' ? 'size-5' : 'size-3';
}

function ChoiceAvatar(props: { agent: AgentChoice; size: 'sm' | 'lg' }) {
  return (
    <Avatar
      size={props.size}
      class="bg-surface text-accent ring ring-edge-muted"
    >
      <Show
        when={props.agent.avatarUrl}
        fallback={
          <Avatar.Fallback>
            <Show
              when={props.agent.macro}
              fallback={<AgentIcon class={iconSize(props.size)} />}
            >
              <MacroLogo class={iconSize(props.size)} />
            </Show>
          </Avatar.Fallback>
        }
      >
        {(url) => <Avatar.Image src={url()} alt="" />}
      </Show>
    </Avatar>
  );
}
