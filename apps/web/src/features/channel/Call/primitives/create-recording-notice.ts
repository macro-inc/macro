import type { CallTokenResponse } from '@service-call/client';
import { type Accessor, createSignal } from 'solid-js';
import type { CallSessionConnectMetadata } from '../CallSessionController';

type ConnectWithToken = (
  token: CallTokenResponse,
  metadata?: CallSessionConnectMetadata
) => Promise<void>;

/**
 * The notice a call's owner asked to show people who join: open once this
 * participant is connected to that call, until they continue or leave. A
 * rejoin or a restored visit has seen it already.
 */
export function createRecordingNotice(options: {
  connect: ConnectWithToken;
  activeCallId: Accessor<string | null>;
}) {
  const [noticeCallId, setNoticeCallId] = createSignal<string | null>(null);

  const connectWithToken: ConnectWithToken = async (token, metadata) => {
    await options.connect(token, metadata);
    if (token.recordingNotice && !metadata?.recovery) {
      setNoticeCallId(token.callId);
    }
  };

  return {
    connectWithToken,
    open: () => {
      const callId = noticeCallId();
      return callId !== null && callId === options.activeCallId();
    },
    dismiss: () => setNoticeCallId(null),
  };
}
