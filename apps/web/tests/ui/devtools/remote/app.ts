import {
  devtoolsEvent,
  registerDevtoolsSource,
  setDevtoolsActive,
} from '../../../../src/lib/devtools';
import {
  devtoolsTabId,
  startDevtoolsBridge,
} from '../../../../src/lib/devtools/remote/bridge';

/**
 * A stand-in for a Macro tab with devtools on: one real source and the
 * bridge. No gate, sign-in or UI.
 */
const LOADS_KEY = 'devtools-remote-fixture:loads';
const loads = Number(sessionStorage.getItem(LOADS_KEY) ?? 0) + 1;
sessionStorage.setItem(LOADS_KEY, String(loads));

declare global {
  interface Window {
    devtoolsRemoteApp: { tabId: string; report: (name: string) => void };
  }
}

setDevtoolsActive(true);
registerDevtoolsSource({
  id: 'remote-fixture',
  title: 'Remote fixture',
  // Counts this tab's loads, so a spec can tell a read after a reload.
  snapshot: () => ({ loads }),
  actions: {
    // Answers first: a page that reloads at once never sends its answer.
    reload: () => {
      setTimeout(() => location.reload());
      return 'reloading';
    },
  },
});
startDevtoolsBridge();
window.devtoolsRemoteApp = {
  tabId: devtoolsTabId(),
  report: (name) => devtoolsEvent('remote-fixture', name),
};
