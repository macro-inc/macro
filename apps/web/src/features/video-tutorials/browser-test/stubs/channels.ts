// A complete channel directory with no support channel, so the video shows no
// support link.
export * from '../../../../lib/core/context/channels';

export function useChannelDirectory() {
  return { channels: () => [], complete: () => true };
}
