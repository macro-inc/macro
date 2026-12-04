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
import { confirmAppWrite, connectAppForPage } from '../components/app-dialogs';
import type { PageMessage } from '../core/frame-message';
import { writeOwnAppAsPerson } from '../queries/own-apps';
import {
  fetchArtifactCredential,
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
 * the viewer and props sent to the page whenever they change. A visitor on
 * a public link gets no credential and only shared reads.
 */
export function createArtifactRuntime(options: {
  documentId: Accessor<string>;
  host: Accessor<'page' | 'embed'>;
  visitor: Accessor<boolean>;
  props: Accessor<Record<string, unknown>>;
  ownDatabaseId: Accessor<string | undefined>;
  /** The connected apps the version calls as its viewer, by slug. */
  apps: Accessor<readonly string[]>;
  /** The page's runtime contract, once it loaded. */
  runtime: Accessor<string | undefined>;
  /** The frame's content token: a visitor's proof for shared reads. */
  token: Accessor<string | undefined>;
  relay: (message: object) => void;
  onContentHeight?: (height: number) => void;
}) {
  const session = () => sessionFor(options.documentId());

  // The session asks consent for the apps the current version names.
  createEffect(
    on([session, options.apps], ([current, apps]) => current.declareApps(apps))
  );

  const bridge = () => {
    const current = session();
    const documentId = options.documentId();
    return createBridge({
      documentId,
      // A visitor, or a person whom only the link lets in, lends the page
      // nothing: shared reads only.
      level: () =>
        options.visitor() || current.linkOnly() ? undefined : current.level(),
      ownDatabaseId: options.ownDatabaseId,
      apps: () => new Set(options.apps()),
      hosts,
      credential: async () => (await current.credential()).token,
      visitorToken: options.token,
      renewCredential: async () => (await current.renew()).token,
      consent: async (app) => await current.ensureConsent(options.host(), app),
      connectApp: connectAppForPage,
      confirmAppWrite,
      writeAsPerson: writeOwnAppAsPerson,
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
    on([options.documentId, options.visitor], () => {
      active = bridge();
    })
  );

  const sendInit = () => {
    if (options.runtime() !== BRIDGED_RUNTIME) return;
    const visitor = options.visitor();
    const lendsNothing = visitor || session().linkOnly();
    const level = lendsNothing ? undefined : session().level();
    options.relay({
      type: 'macro:init',
      viewer: {
        signedIn: !visitor,
        level: level ?? 'view',
        canChange: level !== undefined && level !== 'view',
        consented: !lendsNothing && session().consent() === 'granted',
      },
      props: options.props(),
      // A plain copy: the version's list is a store proxy, which
      // `postMessage` cannot clone.
      apps: [...options.apps()],
    });
  };

  // The page waits for its first `macro:init` before any request; a
  // signed-in viewer's level comes from their credential.
  createEffect(
    on(
      [options.runtime, options.visitor, options.documentId],
      ([runtime, visitor]) => {
        if (runtime !== BRIDGED_RUNTIME) return;
        if (visitor) {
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
