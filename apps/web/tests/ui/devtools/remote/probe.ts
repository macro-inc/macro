import {
  createRemoteClient,
  type RemoteDevtoolsClient,
} from '../../../../src/lib/devtools/remote/remote-client';

/**
 * No tab shows events or calls an action yet. Until one does, a spec adds
 * this module to the devtools page and reaches the tab as a tab would:
 * through a remote client.
 */
declare global {
  interface Window {
    devtoolsRemoteProbe: {
      /** The names of the events heard since `listen`. */
      heard: string[];
      listen: (tabId: string) => Promise<void>;
      act: (action: string) => Promise<unknown>;
    };
  }
}

const SOURCE = 'remote-fixture';
let client: RemoteDevtoolsClient;

window.devtoolsRemoteProbe = {
  heard: [],
  async listen(tabId) {
    client = createRemoteClient(tabId);
    client.subscribe(SOURCE, (event) => this.heard.push(event.name));
    // The tab answers in order, so it has subscribed once this resolves.
    await client.sources();
  },
  act: (action) => client.act(SOURCE, action),
};
