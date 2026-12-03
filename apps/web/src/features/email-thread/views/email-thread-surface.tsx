import type { JSX } from 'solid-js';
import {
  type EmailRenderingContextValue,
  EmailRenderingProvider,
} from '../../email-message/context/email-rendering-context';
import { EmailThreadStateProvider } from '../context/email-thread-state-context';
import {
  type EmailThreadViewContext,
  EmailThreadViewProvider,
} from '../context/email-thread-view-context';
import { createEmailThreadState } from '../primitives/email-thread-state';
import { holdOpenSignals } from '../primitives/open-signals';
import { EmailThreadView, type EmailThreadViewProps } from './email-thread';

export interface EmailThreadSurfaceProps extends EmailThreadViewProps {
  context: EmailThreadViewContext;
  emailRendering: EmailRenderingContextValue;
  /**
   * The host shows the thread before the reader opened it (a card of the
   * Notifications feed): while true, no message loads Macro's read-receipt
   * pixel or a remote image, so no sender is told it was opened.
   */
  holdOpenSignals?: boolean;
  frame?: (content: () => JSX.Element) => JSX.Element;
}

/** Mounts thread state and views with the caller's contexts. */
export function EmailThreadSurface(props: EmailThreadSurfaceProps) {
  const state = createEmailThreadState(props.context.thread, props.host);
  const content = () => <EmailThreadView {...props} />;
  const contexts = holdOpenSignals(
    () => props.holdOpenSignals === true,
    props.context,
    props.emailRendering
  );
  return (
    <EmailThreadViewProvider value={contexts.context}>
      <EmailRenderingProvider value={contexts.rendering}>
        <EmailThreadStateProvider value={state}>
          {props.frame ? props.frame(content) : content()}
        </EmailThreadStateProvider>
      </EmailRenderingProvider>
    </EmailThreadViewProvider>
  );
}
