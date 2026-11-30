import '@fontsource-variable/inter';
import '@app/index.css';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { downloadFile } from '@filesystem/download';
import { ImperativeDialogHost } from '@ui';
import { Show } from 'solid-js';
import { render } from 'solid-js/web';
import {
  type SigningContext,
  SigningProvider,
} from '../context/contracts-context';
import { createLinkSecret } from '../primitives/link-secret';
import { SignerPortal } from '../views/signer-portal';
import { applyFixtureTheme, createFixtureContracts } from './fixture-contracts';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');

function Signing(props: { secret: string }) {
  const signing: SigningContext = {
    ...createFixtureContracts().signing(() => props.secret),
    saveFile: async (file, name) => (await downloadFile(file, name)).saved,
  };
  return (
    <SigningProvider value={signing}>
      <SignerPortal />
    </SigningProvider>
  );
}

function Fixture() {
  // The link's secret is the address's fragment, as on the real page.
  const secret = createLinkSecret();
  return (
    <div class="relative h-dvh bg-page text-ink">
      {/* Keyed: another link opens its own session. */}
      <Show when={secret()} keyed>
        {(link) => <Signing secret={link} />}
      </Show>
      <ImperativeDialogHost />
      <ToastRegion />
    </div>
  );
}

async function start(mount: HTMLElement) {
  await applyFixtureTheme();
  render(() => <Fixture />, mount);
}
fireAndForget(start(root), 'contracts.fixture');
