// The Chat view's selection, held here so the page can show what a row opened.
import { createSignal } from 'solid-js';
import type { ChannelPreviewSelection } from '../../../../next-soup/utils';

export * from '../../../channels-view-context';

const [selected, setSelected] = createSignal<ChannelPreviewSelection>();

export function useChannelsView() {
  return {
    selectedChannel: selected,
    setSelectedChannel: (channel: ChannelPreviewSelection | undefined) => {
      setSelected(channel);
      return true;
    },
  };
}
