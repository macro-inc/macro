import { uiClientId } from '@core/agent-session/ui-client';
import { fireAndForget } from '@core/util/fireAndForget';
import { match } from 'ts-pattern';
import { createLocalClient } from '../registry';
import {
  type DevtoolsAsk,
  type DevtoolsTransport,
  openDevtoolsChannel,
} from './protocol';

/**
 * This tab's id on the devtools channel: the id the app already keeps for the
 * tab in `sessionStorage`. A reload keeps it. A tab duplicated from this one
 * starts with a copy and takes its own soon after it loads, so read the id
 * at each use.
 */
export function devtoolsTabId(): string {
  return uiClientId();
}

/**
 * The app tab's end of the devtools channel. It tells devtools windows that
 * this tab is here, answers their requests from this page's sources, and
 * forwards the events of the sources they subscribed to. Returns the stop.
 */
export function startDevtoolsBridge(transport?: DevtoolsTransport): () => void {
  const local = createLocalClient();
  /** Per source: the window clients that subscribed, and how to stop forwarding. */
  const forwarded = new Map<
    string,
    { clients: Set<string>; stop: () => void }
  >();

  const subscribe = (source: string, client: string) => {
    let forward = forwarded.get(source);
    if (!forward) {
      const stop = local.subscribe(source, (event) =>
        channel.post({ type: 'event', from: devtoolsTabId(), event })
      );
      forward = { clients: new Set(), stop };
      forwarded.set(source, forward);
    }
    forward.clients.add(client);
  };

  const unsubscribe = (source: string, client: string) => {
    const forward = forwarded.get(source);
    if (!forward?.clients.delete(client) || forward.clients.size > 0) return;

    forward.stop();
    forwarded.delete(source);
  };

  const serve = (ask: DevtoolsAsk): unknown =>
    match(ask)
      .with({ op: 'sources' }, () => local.sources())
      .with({ op: 'snapshot' }, ({ source }) => local.snapshot(source))
      .with({ op: 'events' }, ({ source, afterSeq }) =>
        local.events(source, { afterSeq })
      )
      .with({ op: 'act' }, ({ source, action, args }) =>
        local.act(source, action, args)
      )
      .with({ op: 'subscribe' }, ({ source, client }) => {
        subscribe(source, client);
        return null;
      })
      .with({ op: 'unsubscribe' }, ({ source, client }) => {
        unsubscribe(source, client);
        return null;
      })
      .exhaustive();

  const answer = async (id: string, ask: DevtoolsAsk) => {
    try {
      channel.post({ type: 'res', id, ok: true, value: await serve(ask) });
    } catch (error) {
      // A source's own failure, or a value the channel can't copy, such as a
      // function in a snapshot.
      const message = error instanceof Error ? error.message : String(error);
      channel.post({ type: 'res', id, ok: false, error: message });
    }
  };

  const hello = () =>
    channel.post({
      type: 'hello',
      tabId: devtoolsTabId(),
      title: document.title,
      // Without the query and the hash: they can hold a sign-in code.
      url: location.origin + location.pathname,
    });
  const bye = () => channel.post({ type: 'bye', tabId: devtoolsTabId() });

  const channel = openDevtoolsChannel((message) => {
    if (message.type === 'who') hello();
    if (message.type === 'req' && message.to === devtoolsTabId())
      fireAndForget(answer(message.id, message), 'devtools');
  }, transport);

  // A page the browser keeps for Back is not live: it says bye, and hello
  // again when it comes back.
  const onShow = (event: PageTransitionEvent) => {
    if (event.persisted) hello();
  };
  window.addEventListener('pagehide', bye);
  window.addEventListener('pageshow', onShow);
  hello();

  return () => {
    window.removeEventListener('pagehide', bye);
    window.removeEventListener('pageshow', onShow);
    for (const forward of forwarded.values()) forward.stop();
    forwarded.clear();
    bye();
    channel.close();
  };
}
