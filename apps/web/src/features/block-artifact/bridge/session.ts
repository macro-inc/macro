/**
 * One viewer's runtime state for one artifact, shared by every surface that
 * shows it in this app: the page credential (renewed before it expires) and
 * the viewer's consent. Ten embeds of one widget make one credential request
 * and ask for consent once.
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
  grantConsent: (documentId: string) => Promise<unknown>;
  /** Show the consent dialog; `true` for Allow. */
  confirmConsent: () => Promise<boolean>;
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
  /**
   * Whether the page may act as the viewer. A page host asks at once; an
   * embed waits until the person presses Review.
   */
  ensureConsent: (host: 'page' | 'embed') => Promise<boolean>;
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
      if (answer.consent) setConsent('granted');
      else if (consent() === 'unknown' || consent() === 'granted') {
        setConsent('absent');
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

  const review = async (): Promise<boolean> => {
    if (consent() === 'granted') return true;
    if (dialogOpen) return await (waiting ?? Promise.resolve(false));
    dialogOpen = true;
    try {
      const allowed = await deps.confirmConsent();
      if (allowed) {
        await deps.grantConsent(documentId);
        setConsent('granted');
      } else {
        setConsent('declined');
      }
      settle(allowed);
      return allowed;
    } catch {
      setConsent('declined');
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
    async ensureConsent(host) {
      if (consent() === 'unknown') await load();
      const state = consent();
      if (state === 'granted') return true;
      if (state === 'declined') return false;
      if (!waiting) {
        setConsent('pending');
        waiting = new Promise<boolean>((resolve) => {
          answer = resolve;
        });
      }
      const pending = waiting;
      if (host === 'page') await review();
      return await pending;
    },
    review,
    withdrawn() {
      current = undefined;
      setConsent('absent');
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
