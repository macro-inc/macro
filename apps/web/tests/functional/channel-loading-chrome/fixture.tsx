import '../../../src/index.css';
import { ChannelLoading } from '@channel/Channel/ChannelLoading';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { FloatRegionHost } from '@components/app/mobile/float-regions/FloatRegionHost';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal, Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';

type ChannelState = 'none' | 'loading' | 'loaded';

declare global {
  interface Window {
    /** Moves the channel to `state` and reports, in the same task, whether New is on the page. */
    showChannel: (state: ChannelState) => { newShown: boolean };
  }
}

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const params = new URLSearchParams(location.search);
const inPlace = params.has('inPlace');
const edge = params.get('edge') === 'left' ? 'left' : 'bottom';
const [channel, setChannel] = createSignal<ChannelState>('none');
window.showChannel = (state) => {
  setChannel(state);
  return {
    newShown: !!document.querySelector('[data-float-region] [data-new]'),
  };
};

function Fixture() {
  return (
    <div class="relative flex h-dvh flex-col">
      <Switch>
        <Match when={channel() === 'loading'}>
          <ChannelLoading inPlace={inPlace} />
        </Match>
        <Match when={channel() === 'loaded'}>
          <div class="flex-1" />
          {/* The loaded channel's composer, floated as Channel floats it. */}
          <FloatRegion region="accessory">
            <div
              data-testid="composer"
              class="h-14 px-(--mobile-chrome-gutter)"
            />
          </FloatRegion>
        </Match>
      </Switch>
      {/* The page's New button, contributed as MobilePageActionRow does. */}
      <FloatRegion region="accessory" priority={-1}>
        <button type="button" data-new class="pointer-events-auto">
          New
        </button>
      </FloatRegion>
      <FloatRegion region="dock">
        <div class="h-14 w-14" />
      </FloatRegion>
      <FloatRegionHost navigationEdge={edge} />
    </div>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing #root');
render(() => <Fixture />, root);
