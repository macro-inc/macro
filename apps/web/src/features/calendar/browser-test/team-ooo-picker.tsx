import '@fontsource-variable/inter';
import '../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Popover } from '@kobalte/core/popover';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import {
  TeamOooMemberPopoverContent,
  TeamOooMemberSheet,
} from '../../calendar-view/components/TeamOooMemberPicker';
import { useTeamOooMemberSelection } from '../hooks/use-team-ooo';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
const theme = new URLSearchParams(location.search).get('theme');
if (theme) applyTheme(theme === 'dark' ? 'Macro Dark' : 'Macro Light');

/**
 * The Configure teammate picker over the real member choice and its saved
 * preference: the sidebar's popover content on desktop, its sheet on a phone.
 */
function Picker() {
  const choice = useTeamOooMemberSelection();
  const [open, setOpen] = createSignal(false);
  return (
    <main class="flex flex-col gap-3 bg-page p-4 text-ink">
      <p role="status" aria-label="Shown teammates">
        {[...choice.selectedMemberIds()].join(' ')}
      </p>
      <Show
        when={isTouchDevice()}
        fallback={
          <Popover
            open={open()}
            onOpenChange={setOpen}
            placement="bottom-start"
            modal={false}
          >
            <Popover.Trigger class="self-start">
              Configure team calendars
            </Popover.Trigger>
            <Show when={open()}>
              <TeamOooMemberPopoverContent
                choice={choice}
                onClose={() => setOpen(false)}
              />
            </Show>
          </Popover>
        }
      >
        <button type="button" onClick={() => setOpen(true)}>
          Configure team calendars
        </button>
        <TeamOooMemberSheet
          choice={choice}
          open={open()}
          onClose={() => setOpen(false)}
        />
      </Show>
    </main>
  );
}

function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <ChannelDirectoryProvider directory={staticChannelDirectory(() => [])}>
        <Picker />
      </ChannelDirectoryProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
