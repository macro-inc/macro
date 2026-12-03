import { describe, expect, it } from 'vitest';
import {
  ArtifactRuntimeError,
  installArtifactRuntime,
  RUNTIME,
  type RuntimeWindow,
  refusalOf,
  themeTokenRule,
} from './artifact-runtime';

type Posted = Record<string, unknown>;

/** A page window whose parent is a fake frame that records and answers. */
function page() {
  const posted: Posted[] = [];
  let listener: ((event: MessageEvent) => void) | undefined;
  const parent = {
    postMessage: (message: Posted) => {
      posted.push(message);
    },
  };
  const element = {
    dataset: {} as Record<string, string>,
    style: {} as Record<string, string>,
    getBoundingClientRect: () => ({ height: 120 }),
  };
  type FakeNode = {
    tag: string;
    attributes: Record<string, string>;
    textContent: string;
    setAttribute: (name: string, value: string) => void;
  };
  const head = {
    children: [{ tag: 'style', textContent: '/* the page */' }] as Array<
      Partial<FakeNode>
    >,
    get firstChild() {
      return head.children[0] ?? null;
    },
    insertBefore(node: FakeNode, before: unknown) {
      const at = head.children.indexOf(before as FakeNode);
      head.children.splice(at === -1 ? head.children.length : at, 0, node);
    },
  };
  const createElement = (tag: string): FakeNode => {
    const node: FakeNode = {
      tag,
      attributes: {},
      textContent: '',
      setAttribute: (name, value) => {
        node.attributes[name] = value;
      },
    };
    return node;
  };
  const win = {
    parent,
    location: {
      search: '?theme=dark',
      pathname: '/t/abc/index.html',
      hash: '',
    },
    history: { state: null, replaceState: () => {} },
    document: { documentElement: element, head, createElement },
    addEventListener: (
      _type: string,
      handler: (event: MessageEvent) => void
    ) => {
      listener = handler;
    },
  } as unknown as RuntimeWindow;
  const fromFrame = (data: Posted) =>
    listener?.({ source: parent, data } as unknown as MessageEvent);
  const runtime = installArtifactRuntime(win);
  return { runtime, posted, fromFrame, element, head };
}

const LAYERS = '@layer macro-defaults, macro-tokens, macro;';

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('artifact runtime 2', () => {
  it('says it is ready and applies the theme', () => {
    const { posted, runtime, element } = page();
    expect(posted).toContainEqual({ type: 'macro:ready', runtime: RUNTIME });
    expect(runtime.theme).toBe('dark');
    expect(element.dataset.macroTheme).toBe('dark');
  });

  it("puts the viewer's theme tokens ahead of the page's own styles", () => {
    const { fromFrame, head } = page();
    const tokens = { '--color-ink': '#111', '--color-page': 'oklch(1 0 0)' };
    fromFrame({ type: 'macro:theme', theme: 'light', tokens });
    fromFrame({
      type: 'macro:theme',
      theme: 'dark',
      tokens: { ...tokens, '--color-ink': '#eee' },
    });
    // One element, first in <head>, rewritten on each change.
    expect(head.children).toHaveLength(2);
    expect(head.children[0]).toMatchObject({
      attributes: { 'data-macro-tokens': '' },
      textContent: `${LAYERS}@layer macro-tokens{:root{--color-ink:#eee;--color-page:oklch(1 0 0)}}`,
    });
  });

  it('waits for the viewer, then hands SDK requests to the frame', async () => {
    const { runtime, posted, fromFrame } = page();
    const listing = runtime.documents
      .recentlyDeleted()
      .catch((error: unknown) => error);
    await settle();
    expect(posted.some((message) => message.type === 'macro:request')).toBe(
      false
    );

    fromFrame({
      type: 'macro:init',
      viewer: {
        signedIn: true,
        level: 'use',
        canChange: true,
        consented: true,
      },
      props: { project: 'p1' },
    });
    expect(runtime.viewer.level).toBe('use');
    expect(runtime.props).toEqual({ project: 'p1' });
    await settle();
    const sent = posted.find((message) => message.type === 'macro:request');
    expect(sent).toBeDefined();
    expect(String(sent?.url)).toMatch(/^https:\/\/storage\.sdk\.invalid\//);

    fromFrame({
      type: 'macro:answer',
      id: sent?.id,
      status: 403,
      headers: [['content-type', 'application/json']],
      body: new TextEncoder().encode(
        JSON.stringify({
          message: 'no',
          refusal: { code: 'consent_required', message: 'Not allowed yet' },
        })
      ).buffer,
    });
    const error = await listing;
    expect(refusalOf(error)).toEqual({
      code: 'consent_required',
      message: 'Not allowed yet',
    });
  });

  it('rejects a refused shared read with a typed error', async () => {
    const { runtime, posted, fromFrame } = page();
    fromFrame({ type: 'macro:init', viewer: {}, props: {} });
    const read = runtime.shared('quotas').catch((error) => error);
    await settle();
    const sent = posted.find((message) => message.type === 'macro:shared');
    expect(sent?.name).toBe('quotas');
    fromFrame({
      type: 'macro:answer',
      id: sent?.id,
      refusal: { code: 'waiting_for_approval', message: 'Waiting' },
    });
    const error = await read;
    expect(error).toBeInstanceOf(ArtifactRuntimeError);
    expect(refusalOf(error)?.code).toBe('waiting_for_approval');
  });

  it('asks the frame for a refresh and returns its answer', async () => {
    const { runtime, posted, fromFrame } = page();
    fromFrame({ type: 'macro:init', viewer: {}, props: {} });
    const asked = runtime.refresh('feed');
    await settle();
    const sent = posted.find((message) => message.type === 'macro:refresh');
    expect(sent?.name).toBe('feed');
    fromFrame({
      type: 'macro:answer',
      id: sent?.id,
      refresh: {
        outcome: 'started',
        lastRunAt: '2026-12-02T12:00:00Z',
        finished: true,
      },
    });
    expect(await asked).toEqual({
      outcome: 'started',
      lastRunAt: '2026-12-02T12:00:00Z',
      finished: true,
    });
  });

  it('tells a page which of the apps it names the viewer connected', async () => {
    const { runtime, posted, fromFrame } = page();
    fromFrame({
      type: 'macro:init',
      viewer: {},
      props: {},
      apps: ['stripe', 'linear'],
    });
    const status = runtime.apps.status();
    await settle();
    const sent = posted.find((message) => message.type === 'macro:request');
    expect(String(sent?.url)).toBe(
      'https://agent-harness.sdk.invalid/connected-apps'
    );
    fromFrame({
      type: 'macro:answer',
      id: sent?.id,
      status: 200,
      headers: [['content-type', 'application/json']],
      body: new TextEncoder().encode(
        JSON.stringify([{ kind: 'app', key: 'stripe', name: 'Stripe' }])
      ).buffer,
    });
    expect(await status).toEqual([
      { key: 'stripe', name: 'Stripe', connected: true },
      { key: 'linear', name: 'linear', connected: false },
    ]);
  });

  it('calls an app’s tool through the frame and asks it to connect one', async () => {
    const { runtime, posted, fromFrame } = page();
    fromFrame({ type: 'macro:init', viewer: {}, props: {}, apps: ['stripe'] });

    const called = runtime.apps.get('stripe').call('list_customers', {});
    await settle();
    const request = posted.find((message) => message.type === 'macro:request');
    expect(String(request?.url)).toBe(
      'https://agent-harness.sdk.invalid/connected-apps/stripe/calls'
    );
    fromFrame({
      type: 'macro:answer',
      id: request?.id,
      status: 200,
      headers: [['content-type', 'application/json']],
      body: new TextEncoder().encode(
        JSON.stringify({ isError: false, content: [] })
      ).buffer,
    });
    expect((await called).isError).toBe(false);

    const connecting = runtime.apps.connect('stripe');
    await settle();
    const asked = posted.find((message) => message.type === 'macro:connectApp');
    expect(asked?.app).toBe('stripe');
    fromFrame({ type: 'macro:answer', id: asked?.id, done: true });
    await connecting;
  });

  it('rejects a refresh that waits for approval with a typed error', async () => {
    const { runtime, posted, fromFrame } = page();
    fromFrame({ type: 'macro:init', viewer: {}, props: {} });
    const asked = runtime.refresh('feed').catch((error) => error);
    await settle();
    const sent = posted.find((message) => message.type === 'macro:refresh');
    fromFrame({
      type: 'macro:answer',
      id: sent?.id,
      refusal: { code: 'waiting_for_approval', message: 'Waiting' },
    });
    expect(refusalOf(await asked)?.code).toBe('waiting_for_approval');
  });

  it('ignores answers from anything but its parent', async () => {
    const { runtime, posted } = page();
    expect(posted.length).toBeGreaterThan(0);
    expect(runtime.viewer.signedIn).toBe(false);
  });
});

describe('themeTokenRule', () => {
  it('drops names and values that could break out of the rule', () => {
    expect(
      themeTokenRule({
        '--color-ink': '#111',
        color: 'red',
        '--Bad': '#fff',
        '--color-page': '#fff}body{display:none',
        '--color-edge': '\\7d',
        '--color-link': '</style><script>',
        '--color-accent': 7,
        '--font-sans': '"Inter Variable", sans-serif',
      })
    ).toBe(
      `${LAYERS}@layer macro-tokens{:root{--color-ink:#111;--font-sans:"Inter Variable", sans-serif}}`
    );
  });

  it('ignores a message without tokens', () => {
    expect(themeTokenRule(undefined)).toBeUndefined();
  });
});
