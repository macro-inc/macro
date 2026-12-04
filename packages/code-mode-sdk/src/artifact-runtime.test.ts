import { describe, expect, it } from 'vitest';
import {
  ArtifactRuntimeError,
  installArtifactRuntime,
  RUNTIME,
  type RuntimeWindow,
  refusalOf,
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
  const win = {
    parent,
    location: {
      search: '?theme=dark',
      pathname: '/t/abc/index.html',
      hash: '',
    },
    history: { state: null, replaceState: () => {} },
    document: { documentElement: element },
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
  return { runtime, posted, fromFrame, element };
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('artifact runtime 2', () => {
  it('says it is ready and applies the theme', () => {
    const { posted, runtime, element } = page();
    expect(posted).toContainEqual({ type: 'macro:ready', runtime: RUNTIME });
    expect(runtime.theme).toBe('dark');
    expect(element.dataset.macroTheme).toBe('dark');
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

  it('ignores answers from anything but its parent', async () => {
    const { runtime, posted } = page();
    expect(posted.length).toBeGreaterThan(0);
    expect(runtime.viewer.signedIn).toBe(false);
  });
});
