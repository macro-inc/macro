/**
 * One viewer's runtime state for one artifact, shared by every surface that
 * shows it in this app: the page credential (renewed before it expires) and
 * the viewer's consent, with the connected apps it lets the page use. Ten
 * embeds of one widget make one credential request and ask for consent once.
 */

import type {
  ArtifactCredential,
  ArtifactViewerLevel,
} from '@service-storage/artifacts';
import { type Accessor, createRoot, createSignal } from 'solid-js';

/** Renew a credential once this share of its life has passed. */
const RENEW_AFTER_SHARE = 0.6;

/** Where consent stands for this viewer and artifact. */
export type ConsentState =
  /** Not known until the first credential arrives. */
  | 'unknown'
  | 'granted'
  /** Not given; nothing has asked yet. */
  | 'absent'
  /** A request waits for the person's answer. */
  | 'pending'
  /** The person chose Not now; nothing asks again until they review. */
  | 'declined';

/**
 * What the server answered a person outside the owner's organization whom
 * only the artifact's link lets in: no credential, the visitor's view.
 */
export const LINK_ONLY = 'link_only';

export type SessionDeps = {
  fetchCredential: (
    documentId: string
  ) => Promise<ArtifactCredential | typeof LINK_ONLY>;
  /** Record consent, with the apps it lets the page use; answers them all. */
  grantConsent: (
    documentId: string,
    apps: readonly string[]
  ) => Promise<{ apps: string[] }>;
  /**
   * Show the consent dialog naming `apps`; `adding` when the person already
   * consented and is asked only about apps a new version uses. `true` for
   * Allow.
   */
  confirmConsent: (
    apps: readonly string[],
    adding: boolean
  ) => Promise<boolean>;
  now?: () => number;
};

export type ArtifactSession = {
  documentId: string;
  /** The current credential, renewed when most of its life has passed. */
  credential: () => Promise<ArtifactCredential>;
  /** A fresh credential, after a host refused the current one. */
  renew: () => Promise<ArtifactCredential>;
  level: Accessor<ArtifactViewerLevel | undefined>;
  /**
   * Only the artifact's link lets the person in, from outside its owner's
   * organization, so the page gets the visitor's view: shared reads, and
   * nothing runs as them.
   */
  linkOnly: Accessor<boolean>;
  consent: Accessor<ConsentState>;
  /** The connected apps the person lets the page use. */
  allowedApps: Accessor<ReadonlySet<string>>;
  /**
   * Whether an app the version calls waits for the person to allow it,
   * after they consented to the page.
   */
  appsWaiting: Accessor<boolean>;
  /** The connected apps the current version calls, as its declaration says. */
  declareApps: (apps: readonly string[]) => void;
  /**
   * Whether the page may act as the viewer, and use `app` of theirs when one
   * is named. A page host asks at once; an embed waits until the person
   * presses Review.
   */
  ensureConsent: (host: 'page' | 'embed', app?: string) => Promise<boolean>;
  /** Open the consent dialog again, as Review does. */
  review: () => Promise<boolean>;
  /** Forget a withdrawn consent, after the Access tab withdraws it. */
  withdrawn: () => void;
};

function createSession(documentId: string, deps: SessionDeps): ArtifactSession {
  const now = deps.now ?? (() => Date.now());
  const [level, setLevel] = createSignal<ArtifactViewerLevel>();
  const [consent, setConsent] = createSignal<ConsentState>('unknown');
  const [linkOnly, setLinkOnly] = createSignal(false);
  const [declared, setDeclared] = createSignal<readonly string[]>([]);
  const [allowedApps, setAllowedApps] = createSignal<ReadonlySet<string>>(
    new Set()
  );
  const [appsWaiting, setAppsWaiting] = createSignal(false);
  // Apps the person chose Not now for; asked again only when they review.
  const declinedApps = new Set<string>();
  const missingApps = () => declared().filter((app) => !allowedApps().has(app));
  let current: { value: ArtifactCredential; renewAt: number } | undefined;
  let inflight: Promise<ArtifactCredential> | undefined;
  let waiting: Promise<boolean> | undefined;
  let answer: ((allowed: boolean) => void) | undefined;
  let dialogOpen = false;

  const fetchAndKeep = async (): Promise<ArtifactCredential> => {
    try {
      const answer = await deps.fetchCredential(documentId);
      if (answer === LINK_ONLY) {
        setLinkOnly(true);
        throw new Error('only a link opens this artifact for this person');
      }
      setLinkOnly(false);
      const issued = now();
      const life = Math.max(0, Date.parse(answer.expiresAt) - issued);
      current = { value: answer, renewAt: issued + life * RENEW_AFTER_SHARE };
      setLevel(answer.level);
      // A consent the server holds wins over what this app knew; one the
      // person declined here stays declined until they review.
      if (answer.consent) {
        setConsent('granted');
        setAllowedApps(new Set(answer.consent.apps));
      } else if (consent() === 'unknown' || consent() === 'granted') {
        setConsent('absent');
        setAllowedApps(new Set<string>());
      }
      return answer;
    } finally {
      inflight = undefined;
    }
  };

  const load = () => {
    inflight ??= fetchAndKeep();
    return inflight;
  };

  const settle = (allowed: boolean) => {
    const resolve = answer;
    answer = undefined;
    waiting = undefined;
    resolve?.(allowed);
  };

  // Consent covers the apps the version names: the first time all of them,
  // and later only the ones a new version adds.
  const review = async (): Promise<boolean> => {
    const adding = consent() === 'granted';
    const missing = missingApps();
    if (adding && missing.length === 0) return true;
    if (dialogOpen) return await (waiting ?? Promise.resolve(false));
    dialogOpen = true;
    try {
      const allowed = await deps.confirmConsent(
        adding ? missing : declared(),
        adding
      );
      if (allowed) {
        const granted = await deps.grantConsent(documentId, declared());
        setAllowedApps(new Set(granted.apps));
        setConsent('granted');
        declinedApps.clear();
      } else if (adding) {
        for (const app of missing) declinedApps.add(app);
      } else {
        setConsent('declined');
      }
      setAppsWaiting(false);
      settle(allowed);
      return allowed;
    } catch {
      if (!adding) setConsent('declined');
      setAppsWaiting(false);
      settle(false);
      return false;
    } finally {
      dialogOpen = false;
    }
  };

  return {
    documentId,
    async credential() {
      if (current && now() < current.renewAt) return current.value;
      return await load();
    },
    async renew() {
      current = undefined;
      return await load();
    },
    level,
    linkOnly,
    consent,
    allowedApps,
    appsWaiting,
    declareApps(apps) {
      setDeclared([...apps]);
    },
    async ensureConsent(host, app) {
      if (consent() === 'unknown') await load();
      const state = consent();
      const appAllowed = () => app === undefined || allowedApps().has(app);
      if (state === 'granted' && appAllowed()) return true;
      if (state === 'declined') return false;
      // An app the version does not name is never put to the person.
      if (app !== undefined && !declared().includes(app)) return false;
      if (app !== undefined && declinedApps.has(app)) return false;
      if (!waiting) {
        if (state === 'granted') setAppsWaiting(true);
        else setConsent('pending');
        waiting = new Promise<boolean>((resolve) => {
          answer = resolve;
        });
      }
      const pending = waiting;
      if (host === 'page') await review();
      return (await pending) && appAllowed();
    },
    review,
    withdrawn() {
      current = undefined;
      setConsent('absent');
      setAllowedApps(new Set<string>());
    },
  };
}

const sessions = new Map<string, ArtifactSession>();

/** The app's session for `documentId`, made on first use. */
export function artifactSession(
  documentId: string,
  deps: SessionDeps
): ArtifactSession {
  let session = sessions.get(documentId);
  if (!session) {
    session = createRoot(() => createSession(documentId, deps));
    sessions.set(documentId, session);
  }
  return session;
}

/** For tests: a session that is not shared. */
export const createArtifactSessionForTest = createSession;
