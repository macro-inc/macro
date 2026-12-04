/**
 * The render host (`artifact-render.html`): a page the storage service's
 * worker loads in a headless browser to take the picture of an artifact's
 * page that its card on the Artifacts page shows. People never open it.
 *
 * It holds no session and mounts none of the app: Macro's frame document,
 * full viewport, for the frame URL the worker passes, and runtime 2's
 * requests performed by the bridge with the credential the worker passes.
 * The page gets its own database (its SQL reads held to that database
 * alone) and its shared reads, which everyone who can open the artifact
 * sees, and nothing else: consent is never given, so
 * a request for workspace data is refused; a change needs a gesture, which
 * a render never has; and it opens no link, asks for no access and starts
 * no refresh. The credential and the frame URL are never logged.
 */

import '../../../index.css';
import { frameThemeTokens } from '@app/features/theme/utils/frame-theme';
import { SERVER_HOSTS } from '@core/constant/servers';
import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, on, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { createBridge, type RefusalCode } from '../bridge/bridge';
import { artifactLimits } from '../bridge/limiter';
import {
  isViewerOwnRead,
  ownDatabaseSqlRead,
  serviceHosts,
} from '../bridge/routing';
import { ArtifactFrame } from '../components/artifact-frame';
import type { PageMessage } from '../core/frame-message';
import { createArtifactFrame } from '../primitives/create-artifact-frame';
import {
  createRenderSettle,
  type RenderOutcome,
  type RenderSettle,
} from '../primitives/create-render-settle';

/** What the worker passes for one render. */
type RenderPayload = {
  documentId: string;
  /** The frame document to embed, its page URL and token in the fragment. */
  frameUrl: string;
  /** A view-scoped runtime credential for the page's requests, if any. */
  credential: string | null;
  /** The artifact's own database, which the page reads without consent. */
  ownDatabaseId: string | null;
};

declare global {
  interface Window {
    renderArtifactPreview: (
      payload: RenderPayload
    ) => Promise<{ ok: true } | { ok: false; reason: string }>;
  }
}

/** The runtime contract that has the SDK bridge. */
const BRIDGED_RUNTIME = '2';

/** How long the stand-in content token says it lasts. */
const VIEW_LIFETIME_MS = 5 * 60_000;

const HOSTS = serviceHosts(SERVER_HOSTS);

/**
 * Plain words for a refusal: the page may show them, and the picture may
 * catch them. Not translated: a render has no viewer and no language.
 */
function describe(code: RefusalCode): string {
  if (code === 'consent_required' || code === 'sign_in_required') {
    return 'Open this page in Macro to see this.';
  }
  return 'Not available in a preview.';
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

/** The frame document and the page's runtime for one render. */
function RenderedArtifact(props: {
  payload: RenderPayload;
  settle: RenderSettle;
}) {
  const { payload, settle } = props;
  const themeTokens = frameThemeTokens(document.documentElement);

  const bridge = createBridge({
    documentId: payload.documentId,
    level: () => (payload.credential ? 'view' : undefined),
    ownDatabaseId: () => payload.ownDatabaseId ?? undefined,
    // The owner's credential reads more of the database than a reader's;
    // the picture shows only what every reader's page could read.
    refuseOwnPath: (path) =>
      !payload.ownDatabaseId || !isViewerOwnRead(path, payload.ownDatabaseId),
    // Pages read their own database with SQL, which would need consent: a
    // render sends it held to that database alone, which every reader reads.
    ownWorkspaceRead: (method, path, body) =>
      payload.ownDatabaseId
        ? ownDatabaseSqlRead(method, path, body, payload.ownDatabaseId)
        : undefined,
    hosts: HOSTS,
    credential: async () => {
      if (!payload.credential) throw new Error('No credential');
      return await Promise.resolve(payload.credential);
    },
    renewCredential: async () => {
      if (!payload.credential) throw new Error('No credential');
      return await Promise.resolve(payload.credential);
    },
    visitorToken: () => undefined,
    // Nothing acts as a person in a render.
    consent: async () => await Promise.resolve(false),
    admit: (write) =>
      (write ? artifactLimits.writes : artifactLimits.reads).take(
        payload.documentId
      ),
    describe,
    confirmOpenUrl: async () => await Promise.resolve(false),
    openUrl: () => {},
    requestAccess: async () => await Promise.resolve(false),
    fetch: (input, init) => fetch(input, init),
  });

  const performRequest = async (message: unknown) => {
    settle.requestStarted();
    try {
      // A render takes no input, so nothing is ever a gesture.
      const answer = await bridge.handle(message, false);
      if (answer) frame.relay(answer);
    } finally {
      settle.requestEnded();
    }
  };

  const onPageMessage = (message: Exclude<PageMessage, { kind: 'ready' }>) => {
    if (message.kind === 'size') return;
    if (frame.runtime() !== BRIDGED_RUNTIME) return;
    const request = message.message;
    // A refresh would run the artifact's routine; a render never starts one.
    if (
      isRecord(request) &&
      request.type === 'macro:refresh' &&
      typeof request.id === 'number'
    ) {
      frame.relay({
        type: 'macro:answer',
        id: request.id,
        refusal: { code: 'unavailable', message: describe('unavailable') },
      });
      return;
    }
    fireAndForget(performRequest(request), 'artifact-render-request');
  };

  const frame = createArtifactFrame({
    documentId: () => payload.documentId,
    version: () => undefined,
    scene: () => undefined,
    theme: () => 'light',
    themeTokens: () => themeTokens,
    // The worker already holds the view: its frame URL is all there is.
    fetchView: async () =>
      await Promise.resolve({
        frameUrl: payload.frameUrl,
        pageUrl: '',
        token: '',
        version: 1,
        expiresAt: new Date(Date.now() + VIEW_LIFETIME_MS).toISOString(),
      }),
    onPageMessage,
  });

  createEffect(
    on(frame.ready, (ready) => {
      if (!ready) return;
      // The page waits for its first `macro:init` before any request.
      if (frame.runtime() === BRIDGED_RUNTIME) {
        frame.relay({
          type: 'macro:init',
          viewer: {
            signedIn: payload.credential !== null,
            level: 'view',
            canChange: false,
            consented: false,
          },
          props: {},
          presenting: false,
        });
      }
      settle.ready();
    })
  );
  createEffect(
    on(frame.error, (error) => {
      if (error !== undefined) settle.refused();
    })
  );

  return (
    <div
      style={{ position: 'fixed', inset: 0, width: '100vw', height: '100vh' }}
    >
      <Show when={frame.src()}>
        {(src) => (
          <ArtifactFrame src={src()} title="Artifact" onLoad={frame.attach} />
        )}
      </Show>
    </div>
  );
}

let dispose = () => {};

window.renderArtifactPreview = async (payload) => {
  dispose();
  const root = document.getElementById('root');
  if (!root) return { ok: false, reason: 'no_root' };
  document.documentElement.style.colorScheme = 'light';
  const settle = createRenderSettle({ fontsReady: document.fonts.ready });
  dispose = render(
    () => <RenderedArtifact payload={payload} settle={settle} />,
    root
  );
  const outcome: RenderOutcome = await settle.outcome;
  return outcome;
};
