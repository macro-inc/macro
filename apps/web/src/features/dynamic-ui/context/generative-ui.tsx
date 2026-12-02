/**
 * What a view needs from the surface showing it: whether generative UI is
 * on, and a way to answer the agent for the `choices` widget. Both come from
 * the host; without one a view reads the flag itself and its choices stay
 * read-only.
 */

import { useFeatureFlag, useOptionalPosthog } from '@app/lib/analytics/posthog';
import { enableGenerativeUi } from '@core/constant/featureFlags';
import {
  type Accessor,
  createContext,
  type JSX,
  type ParentProps,
  useContext,
} from 'solid-js';

/** Whether the new widgets render; `loading` until the flag has answered. */
export type GenerativeUiState = 'on' | 'off' | 'loading';

const GenerativeUiFlagContext = createContext<Accessor<GenerativeUiState>>();

/** Pins the flag for a subtree: galleries, fixtures and tests. */
export function GenerativeUiFlag(
  props: ParentProps<{ enabled: boolean }>
): JSX.Element {
  return (
    <GenerativeUiFlagContext.Provider
      value={() => (props.enabled ? 'on' : 'off')}
    >
      {props.children}
    </GenerativeUiFlagContext.Provider>
  );
}

/**
 * The `enable-generative-ui` flag where a view renders. Outside the app's
 * PostHog provider only an env or dev override can turn it on.
 */
export function useGenerativeUi(): Accessor<GenerativeUiState> {
  const pinned = useContext(GenerativeUiFlagContext);
  if (pinned) return pinned;
  const override = enableGenerativeUi.override;
  if (override !== undefined) return () => (override ? 'on' : 'off');
  if (!useOptionalPosthog()) return () => 'off';
  const flag = useFeatureFlag(enableGenerativeUi);
  return () => {
    const current = flag();
    if (current.loading) return 'loading';
    return current.enabled ? 'on' : 'off';
  };
}

/**
 * How a sent reply ended: taken, refused (nothing was sent, so it can be
 * picked again), or unknown (it may have been taken, so it is not sent twice).
 */
export type ReplyOutcome = 'sent' | 'refused' | 'unknown';

/** How a view answers the agent that showed it. */
export type ViewReplyHost = {
  /** Send text as the person's next message in the same conversation. */
  send: (text: string) => Promise<ReplyOutcome>;
  /**
   * The person's first message after this view, once there is one: the
   * view's question has been answered, by a pick or by typing.
   */
  answer: Accessor<string | undefined>;
  /**
   * Whether a pick can be sent now: the reader may write in the
   * conversation and the agent is not mid-turn.
   */
  canReply: Accessor<boolean>;
};

const ViewReplyContext = createContext<ViewReplyHost>();

export function ViewReplyProvider(
  props: ParentProps<{ host: ViewReplyHost }>
): JSX.Element {
  return (
    <ViewReplyContext.Provider value={props.host}>
      {props.children}
    </ViewReplyContext.Provider>
  );
}

/** The reply host, absent where a view is only read (a channel, a gallery). */
export function useViewReply(): ViewReplyHost | undefined {
  return useContext(ViewReplyContext);
}
