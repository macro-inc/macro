import { SERVER_HOSTS } from '@core/constant/servers';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { type Accessor, createEffect, on } from 'solid-js';
import { createBridge } from '../bridge/bridge';
import {
  confirmConsent,
  confirmOpenUrl,
  describeRefusal,
  openConfirmedUrl,
  requestEntityAccess,
} from '../bridge/dialogs';
import { artifactLimits } from '../bridge/limiter';
import { serviceHosts } from '../bridge/routing';
import { type ArtifactSession, artifactSession } from '../bridge/session';
import type { PageMessage } from '../core/frame-message';
import {
  fetchArtifactCredential,
  fetchPreviewSharedRead,
  grantArtifactConsent,
} from '../queries/runtime';

/** The runtime contract that has the SDK bridge. */
const BRIDGED_RUNTIME = '2';

const hosts = serviceHosts(SERVER_HOSTS);

/** The app's session for an artifact, over the storage service. */
export function sessionFor(documentId: string): ArtifactSession {
  return artifactSession(documentId, {
    fetchCredential: fetchArtifactCredential,
    grantConsent: grantArtifactConsent,
    confirmConsent,
  });
}

/**
 * Runtime 2 for one surface: the page's requests through the bridge, and
 * the viewer, props and presenting sent to the page whenever they change. A
 * visitor on a public link gets no credential and only shared reads, and so
 * does a preview (a card on the Artifacts page), which reads them through the
 * person's session and shows the page as a visitor would see it.
 */
export function createArtifactRuntime(options: {
  documentId: Accessor<string>;
  host: Accessor<'page' | 'embed'>;
  visitor: Accessor<boolean>;
  /** A card's preview: no credential, shared reads only, never consent. */
  preview: Accessor<boolean>;
  props: Accessor<Record<string, unknown>>;
  /** Whether the person is presenting the page full screen. */
  presenting: Accessor<boolean>;
  ownDatabaseId: Accessor<string | undefined>;
  /** The page's runtime contract, once it loaded. */
  runtime: Accessor<string | undefined>;
  /** The frame's content token: a visitor's proof for shared reads. */
  token: Accessor<string | undefined>;
  relay: (message: object) => void;
  onContentHeight?: (height: number) => void;
}) {
  const session = () => sessionFor(options.documentId());
  /** Whether the page gets no credential and so nothing but shared reads. */
  const holdsNothing = () => options.visitor() || options.preview();

  const bridge = () => {
    const current = session();
    const documentId = options.documentId();
    return createBridge({
      documentId,
      // A visitor, a preview, or a person whom only the link lets in, lends
      // the page nothing: shared reads only.
      level: () =>
        holdsNothing() || current.linkOnly() ? undefined : current.level(),
      ownDatabaseId: options.ownDatabaseId,
      hosts,
      credential: async () => (await current.credential()).token,
      visitorToken: options.token,
      preview: options.preview()
        ? {
            shared: async (name) =>
              await fetchPreviewSharedRead(documentId, name),
          }
        : undefined,
      renewCredential: async () => (await current.renew()).token,
      consent: async () => await current.ensureConsent(options.host()),
      admit: (write) =>
        (write ? artifactLimits.writes : artifactLimits.reads).take(documentId),
      describe: describeRefusal,
      confirmOpenUrl,
      openUrl: openConfirmedUrl,
      requestAccess: requestEntityAccess,
      fetch: (input, init) => fetch(input, init),
    });
  };

  let active: ReturnType<typeof bridge> | undefined;
  createEffect(
    on([options.documentId, options.visitor, options.preview], () => {
      active = bridge();
    })
  );

  const sendInit = () => {
    if (options.runtime() !== BRIDGED_RUNTIME) return;
    // A preview shows the page as a visitor sees it, signed out.
    const signedOut = holdsNothing();
    const lendsNothing = signedOut || session().linkOnly();
    const level = lendsNothing ? undefined : session().level();
    options.relay({
      type: 'macro:init',
      viewer: {
        signedIn: !signedOut,
        level: level ?? 'view',
        canChange: level !== undefined && level !== 'view',
        consented: !lendsNothing && session().consent() === 'granted',
      },
      props: options.props(),
      presenting: options.presenting(),
    });
  };

  // The page waits for its first `macro:init` before any request; a
  // signed-in viewer's level comes from their credential.
  createEffect(
    on(
      [options.runtime, holdsNothing, options.documentId],
      ([runtime, signedOut]) => {
        if (runtime !== BRIDGED_RUNTIME) return;
        if (signedOut) {
          sendInit();
          return;
        }
        const init = async () => {
          try {
            await session().credential();
          } catch {
            // Sent anyway: a refused or failed credential leaves the page
            // its own data and shared reads.
          }
          sendInit();
        };
        fireAndForget(init(), 'artifact-runtime-init');
      }
    )
  );
  createEffect(
    on(
      [
        options.props,
        options.presenting,
        () => session().consent(),
        () => session().level(),
        () => session().linkOnly(),
      ],
      sendInit,
      { defer: true }
    )
  );

  return {
    session,
    /** Handle a page message the frame relayed. */
    onPageMessage(message: Exclude<PageMessage, { kind: 'ready' }>) {
      if (message.kind === 'size') {
        options.onContentHeight?.(message.height);
        return;
      }
      if (options.runtime() !== BRIDGED_RUNTIME || !active) return;
      const current = active;
      // One span per page request, from the frame's relay to the answer:
      // the check, any consent wait, and the call to the service.
      const span = Telemetry.span('artifact.page_request');
      span.setAttr('artifact.document_id', options.documentId());
      span.setAttr('artifact.gesture', message.gesture);
      const perform = async () => {
        try {
          const answer = await current.handle(
            message.message,
            message.gesture,
            (outcome) => {
              span.setAttr('artifact.request_kind', outcome.kind);
              span.setAttr('artifact.request_write', outcome.write);
              span.setAttr('artifact.request_status', String(outcome.status));
            }
          );
          if (answer && current === active) options.relay(answer);
        } finally {
          span.end();
        }
      };
      fireAndForget(perform(), 'artifact-runtime-request');
    },
  };
}
