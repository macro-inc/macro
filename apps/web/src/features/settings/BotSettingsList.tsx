import { BotAvatar } from '@channel/Bots/BotAvatar';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import BotIcon from '@icon/system/regular/robot.svg';
import { useBotChannelsQuery } from '@queries/bots/bots';
import type { Bot } from '@service-storage/generated/schemas/bot';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { For, Show } from 'solid-js';
import { SettingsRowsSkeleton } from './components/settings-skeletons';
import { SettingsCard, SettingsPage, SettingsSection } from './primitives';

function BotSettingsRow(props: { bot: Bot; onOpen: (botId: string) => void }) {
  const channelsQuery = useBotChannelsQuery(() => props.bot.id);
  const channels = () => channelsQuery.data ?? [];
  const ownerLabel = () =>
    props.bot.owner?.type === 'team' ? 'Team' : 'Personal';

  const channelSummary = () => {
    if (channels().length === 0) return 'Not in any channels yet';
    if (channels().length === 1) {
      return `In ${channels()[0]?.name ?? '1 channel'}`;
    }
    return `In ${channels().length} channels`;
  };

  const summary = () => (
    <Show
      when={!channelsQuery.isLoading}
      fallback={
        <Skeleton.Root label="Loading channels" class="inline-flex">
          <Skeleton.Line size="xs" width={96} />
        </Skeleton.Root>
      }
    >
      {channelSummary()}
    </Show>
  );

  return (
    <button
      type="button"
      class="flex w-full items-center gap-4 px-6 py-4 text-left outline-none hover:bg-hover focus-visible:bg-hover mobile:items-start touch:px-4"
      onClick={() => props.onOpen(props.bot.id)}
    >
      <BotAvatar bot={props.bot} size="lg" />
      <div class="min-w-0 flex-1">
        <div class="flex min-w-0 items-center gap-2">
          <span class="truncate text-sm font-medium text-ink">
            {props.bot.name}
          </span>
          <span class="truncate text-xs text-ink-extra-muted">
            @{props.bot.handle}
          </span>
          <span class="shrink-0 rounded-full border border-edge-muted px-2 py-0.5 font-mono text-xxs font-medium uppercase text-ink-extra-muted">
            {ownerLabel()}
          </span>
        </div>
        <div class="mt-0.5 truncate text-xs text-ink-muted">
          {props.bot.description || summary()}
        </div>
        <Show when={props.bot.description}>
          <div class="mt-1 text-xs text-ink-extra-muted">{summary()}</div>
        </Show>
      </div>
      <CaretRightIcon class="size-4 shrink-0 text-ink-extra-muted" />
    </button>
  );
}

export function BotSettingsList(props: {
  bots?: Bot[];
  loading: boolean;
  onCreate: () => void;
  onOpen: (botId: string) => void;
}) {
  return (
    <SettingsPage
      title="Bots"
      description="A bot is an account your program uses to read and send channel messages. Create a bot, add it to channels, then use its token with the Macro SDK to control it."
      actions={
        <Button variant="primary" size="sm" onClick={props.onCreate}>
          <PlusIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
          Create bot
        </Button>
      }
    >
      <SettingsSection
        title="Your bots"
        description="Manage your bots, their channels, and access tokens."
      >
        <SettingsCard>
          <Show
            when={!props.loading}
            fallback={
              <SettingsRowsSkeleton label="Loading bots" leading="avatar" />
            }
          >
            <Show
              when={(props.bots?.length ?? 0) > 0}
              fallback={
                <div class="flex min-h-52 flex-col items-center justify-center px-8 text-center">
                  <div class="flex size-11 items-center justify-center rounded-xl bg-accent-bg text-accent">
                    <BotIcon class="size-6" />
                  </div>
                  <div class="mt-3 text-sm font-medium text-ink">
                    Create your first bot
                  </div>
                  <div class="mt-1 max-w-80 text-xs text-ink-muted">
                    Give your program a name and profile in Macro. We’ll
                    generate a token when you create the bot.
                  </div>
                  <Button
                    class="mt-4"
                    variant="primary"
                    size="sm"
                    onClick={props.onCreate}
                  >
                    <PlusIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
                    Create bot
                  </Button>
                </div>
              }
            >
              <For each={props.bots}>
                {(bot) => <BotSettingsRow bot={bot} onOpen={props.onOpen} />}
              </For>
            </Show>
          </Show>
        </SettingsCard>
      </SettingsSection>
    </SettingsPage>
  );
}
