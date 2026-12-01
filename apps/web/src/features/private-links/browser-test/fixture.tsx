import '@fontsource-variable/inter';
import '../../../index.css';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { createPrivateLinkResolution } from '../queries/resolution';
import { PrivateLinkOpener } from '../views/private-link-opener';

document.documentElement.dataset.themeLight = 'true';
for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}

/**
 * The real opener, resolve query and storage client over a scripted network.
 * Sign-in comes from `?signedOut`, and opening a path shows it in place of
 * the link, where the app's router would show the item.
 */
function Fixture() {
  const params = new URLSearchParams(window.location.search);
  const token = params.get('token') ?? '';
  const authenticated = () => !params.has('signedOut');
  const [opened, setOpened] = createSignal<string>();
  const [signInAsked, setSignInAsked] = createSignal(false);
  const { resolution, retry } = createPrivateLinkResolution(
    () => token,
    authenticated
  );

  return (
    <main class="h-screen w-full bg-surface">
      <Show
        when={opened()}
        fallback={
          <PrivateLinkOpener
            sources={{
              authenticated,
              email: () => 'viewer@example.com',
              resolution,
              retry,
              open: (path) => {
                setOpened(path);
                return true;
              },
              signIn: () => setSignInAsked(true),
            }}
          />
        }
      >
        {(path) => <p data-testid="opened-item">{path()}</p>}
      </Show>
      <Show when={signInAsked()}>
        <p data-testid="sign-in-asked">sign in</p>
      </Show>
    </main>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <Fixture />
      </QueryClientProvider>
    ),
    root
  );
