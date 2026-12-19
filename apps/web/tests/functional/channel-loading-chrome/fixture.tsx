import '../../../src/index.css';
import { ChannelLoading } from '@channel/Channel/ChannelLoading';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { FloatRegionHost } from '@components/app/mobile/float-regions/FloatRegionHost';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';

declare global {
  interface Window {
    finishLoading: () => void;
  }
}

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const inPlace = new URLSearchParams(location.search).has('inPlace');
const [loading, setLoading] = createSignal(true);
window.finishLoading = () => setLoading(false);

function Fixture() {
  return (
    <div class="relative flex h-dvh flex-col">
      <Show when={loading()}>
        <ChannelLoading inPlace={inPlace} />
      </Show>
      {/* The page's New button, contributed as MobilePageActionRow does. */}
      <FloatRegion region="accessory" priority={-1}>
        <button type="button" class="pointer-events-auto">
          New
        </button>
      </FloatRegion>
      <FloatRegionHost />
    </div>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing #root');
render(() => <Fixture />, root);
