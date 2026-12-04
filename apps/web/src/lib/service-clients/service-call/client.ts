import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import { safeFetch } from '@core/util/safeFetch';

import type { ActiveCallsResponse } from '@service-storage/generated/schemas/activeCallsResponse';
import type { ActiveMeeting as ApiActiveMeeting } from '@service-storage/generated/schemas/activeMeeting';
import type { CallActiveResponse } from '@service-storage/generated/schemas/callActiveResponse';
import type { CallRecord } from '@service-storage/generated/schemas/callRecord';
import type { CallRecordingPart } from '@service-storage/generated/schemas/callRecordingPart';
import type { CallRecordingResumed } from '@service-storage/generated/schemas/callRecordingResumed';
import type { CallRecordingSettings } from '@service-storage/generated/schemas/callRecordingSettings';
import type { CallRecordingStopped } from '@service-storage/generated/schemas/callRecordingStopped';
import type { CallTokenResponse as ApiCallTokenResponse } from '@service-storage/generated/schemas/callTokenResponse';
import type { CreateMeetingRequest } from '@service-storage/generated/schemas/createMeetingRequest';
import type { GuestChatMessage } from '@service-storage/generated/schemas/guestChatMessage';
import type { GuestChatPage } from '@service-storage/generated/schemas/guestChatPage';
import type { GuestChatPatch } from '@service-storage/generated/schemas/guestChatPatch';
import type { GuestChatPost } from '@service-storage/generated/schemas/guestChatPost';
import type { GuestChatThread as ApiGuestChatThread } from '@service-storage/generated/schemas/guestChatThread';
import type { InviteMeetingUsersRequest } from '@service-storage/generated/schemas/inviteMeetingUsersRequest';
import type { JoinCallRequest } from '@service-storage/generated/schemas/joinCallRequest';
import type { LeaveCallResponse } from '@service-storage/generated/schemas/leaveCallResponse';
import type { Meeting as ApiMeeting } from '@service-storage/generated/schemas/meeting';
import type { MeetingPreparation } from '@service-storage/generated/schemas/meetingPreparation';
import type { ReactionInput } from '@service-storage/generated/schemas/reactionInput';
import type { UpdateMeetingRequest } from '@service-storage/generated/schemas/updateMeetingRequest';
import type { Message } from '@service-storage/messages';

export type {
  CallRecord,
  CallRecordingPart,
  CallRecordingResumed,
  CallRecordingSettings,
  CallRecordingStopped,
  CreateMeetingRequest,
  GuestChatMessage,
  GuestChatPage,
  GuestChatPatch,
  UpdateMeetingRequest,
};

// Rust serializes the nullable thread field explicitly; Orval marks Option<T> optional.
export type GuestChatThread = Required<ApiGuestChatThread>;

// Rust serializes these nullable fields explicitly; Orval marks Option<T> optional.
// STUB(call-recording-discard): `recordingDiscarded` comes from the backend
// branch's regenerated schema; drop this intersection when merging it.
export type CallTokenResponse = Required<ApiCallTokenResponse> & {
  recordingDiscarded?: boolean;
};

// STUB(call-recording-discard): replaced by the generated schema.
export type CallRecordingDiscarded = { callId: string; discardedAt: string };
export type Meeting = Required<ApiMeeting>;
export type ActiveMeeting = Required<ApiActiveMeeting>;

/** Display-only waiting-room data; no account identities or call contents. */
export type MeetingParticipants = {
  participants: { displayName: string; avatarUrl: string | null }[];
};

const host: string = SERVER_HOSTS['document-storage-service'];

export const callServiceClient = {
  getGuestChatThread(callId: string, token: string) {
    return safeFetch<GuestChatThread>(
      `${host}/call/guest-chat/${encodeURIComponent(callId)}/thread`,
      { credentials: 'omit', headers: { Authorization: `Bearer ${token}` } }
    );
  },
  postGuestChatMessage(callId: string, token: string, input: GuestChatPost) {
    return safeFetch<Message>(
      `${host}/call/guest-chat/${encodeURIComponent(callId)}/messages`,
      {
        method: 'POST',
        credentials: 'omit',
        headers: { Authorization: `Bearer ${token}` },
        body: JSON.stringify(input),
      }
    );
  },
  patchGuestChatMessage(
    callId: string,
    token: string,
    messageId: string,
    input: GuestChatPatch
  ) {
    return safeFetch<Message>(
      `${host}/call/guest-chat/${encodeURIComponent(callId)}/messages/${encodeURIComponent(messageId)}`,
      {
        method: 'PATCH',
        credentials: 'omit',
        headers: { Authorization: `Bearer ${token}` },
        body: JSON.stringify(input),
      }
    );
  },
  deleteGuestChatMessage(callId: string, token: string, messageId: string) {
    return safeFetch<Record<string, never>>(
      `${host}/call/guest-chat/${encodeURIComponent(callId)}/messages/${encodeURIComponent(messageId)}`,
      {
        method: 'DELETE',
        credentials: 'omit',
        headers: { Authorization: `Bearer ${token}` },
      }
    );
  },
  reactGuestChatMessage(
    callId: string,
    token: string,
    messageId: string,
    input: ReactionInput
  ) {
    return safeFetch<Message>(
      `${host}/call/guest-chat/${encodeURIComponent(callId)}/messages/${encodeURIComponent(messageId)}/reactions`,
      {
        method: 'POST',
        credentials: 'omit',
        headers: { Authorization: `Bearer ${token}` },
        body: JSON.stringify(input),
      }
    );
  },
  prepareMeeting() {
    return fetchWithToken<MeetingPreparation>(`${host}/call/meetings/prepare`, {
      method: 'POST',
    });
  },
  cancelMeetingPreparation(id: string) {
    return fetchWithToken<Record<string, never>>(
      `${host}/call/meetings/prepare/${encodeURIComponent(id)}`,
      { method: 'DELETE', keepalive: true }
    );
  },
  inviteMeetingUsers(shareToken: string, userIds: string[]) {
    const body: InviteMeetingUsersRequest = { userIds };
    return fetchWithToken<Record<string, never>>(
      `${host}/call/meetings/invite/${encodeURIComponent(shareToken)}/users`,
      { method: 'POST', body: JSON.stringify(body) }
    );
  },
  createMeeting(body: CreateMeetingRequest) {
    return fetchWithToken<Meeting>(`${host}/call/meetings`, {
      method: 'POST',
      body: JSON.stringify(body),
    });
  },

  updateMeeting(meetingId: string, body: UpdateMeetingRequest) {
    return fetchWithToken<Meeting>(
      `${host}/call/meetings/${encodeURIComponent(meetingId)}`,
      { method: 'PATCH', body: JSON.stringify(body) }
    );
  },

  async getMeetings() {
    return (
      await fetchWithToken<{ meetings: Meeting[] }, 'MEETINGS_UNAVAILABLE'>(
        `${host}/call/meetings`,
        {
          errorResponseHandler: async (response) => {
            if (response.status === 400) {
              const body = await response.json().catch(() => undefined);
              // Older servers route the literal "meetings" as a channel UUID.
              if (body?.message === 'Bad request: Invalid channel ID format')
                return {
                  code: 'MEETINGS_UNAVAILABLE',
                  message:
                    'Quick and scheduled calls are not available on this server yet.',
                };
            }
            return {
              code:
                response.status === 401
                  ? 'UNAUTHORIZED'
                  : response.status === 403
                    ? 'FORBIDDEN'
                    : response.status === 404
                      ? 'NOT_FOUND'
                      : response.status >= 500
                        ? 'SERVER_ERROR'
                        : 'HTTP_ERROR',
              message: `HTTP error! status: ${response.status}`,
            };
          },
        }
      )
    ).map((result) => result.meetings);
  },

  /** Live Quick Calls the current user created, attended, or was invited to. */
  async getActiveMeetings() {
    return (
      await fetchWithToken<{ meetings: ActiveMeeting[] }>(
        `${host}/call/meetings/active`
      )
    ).map((result) => result.meetings);
  },

  cancelMeeting(meetingId: string) {
    return fetchWithToken<Record<string, never>>(
      `${host}/call/meetings/${encodeURIComponent(meetingId)}`,
      { method: 'DELETE' }
    );
  },

  getCallLink(callId: string) {
    return fetchWithToken<Meeting>(
      `${host}/call/record/${encodeURIComponent(callId)}/link`,
      { method: 'POST' }
    );
  },

  getMeeting(shareToken: string) {
    return safeFetch<Meeting>(
      `${host}/call/join/${encodeURIComponent(shareToken)}`,
      { credentials: 'omit' }
    );
  },

  getMeetingParticipants(shareToken: string, authenticated: boolean) {
    const path = `/join/${encodeURIComponent(shareToken)}/participants`;
    return authenticated
      ? fetchWithToken<MeetingParticipants>(`${host}/call/meetings${path}`)
      : safeFetch<MeetingParticipants>(`${host}/call${path}`, {
          credentials: 'omit',
        });
  },

  joinMeeting(shareToken: string) {
    return fetchWithToken<CallTokenResponse>(
      `${host}/call/meetings/join/${encodeURIComponent(shareToken)}`,
      { method: 'POST' }
    );
  },

  joinMeetingAsGuest(shareToken: string, displayName: string) {
    return safeFetch<CallTokenResponse>(
      `${host}/call/join/${encodeURIComponent(shareToken)}`,
      {
        method: 'POST',
        credentials: 'omit',
        body: JSON.stringify({ displayName }),
      }
    );
  },

  leaveMeeting(shareToken: string, token: string) {
    return safeFetch<LeaveCallResponse>(
      `${host}/call/join/${encodeURIComponent(shareToken)}/leave`,
      {
        method: 'POST',
        keepalive: true,
        credentials: 'omit',
        headers: { Authorization: `Bearer ${token}` },
      }
    );
  },

  async getOrCreateCall(channelId: string) {
    return (
      await fetchWithToken<CallTokenResponse>(`${host}/call/${channelId}`, {
        method: 'GET',
      })
    ).map((result) => result);
  },

  /** Join exactly this live session; an ended call never starts a replacement. */
  joinCall(callId: string) {
    const body: JoinCallRequest = { onOtherCall: 'switch', replace: true };
    return fetchWithToken<CallTokenResponse>(
      `${host}/call/record/${encodeURIComponent(callId)}/join`,
      {
        method: 'POST',
        body: JSON.stringify(body),
      }
    );
  },

  async leaveCall(channelId: string) {
    return (
      await fetchWithToken<LeaveCallResponse>(`${host}/call/${channelId}`, {
        method: 'DELETE',
      })
    ).map((result) => result);
  },

  /**
   * `POST /call/record/{callId}/decline`: declines this ringing call without
   * joining it, so the user's other devices stop ringing. Bound to `callId`
   * so a stale ring cannot decline a newer call in the same channel. 404 when
   * the call already ended or was replaced.
   */
  async declineCall(callId: string) {
    return (
      await fetchWithToken<Record<string, never>>(
        `${host}/call/record/${callId}/decline`,
        { method: 'POST' }
      )
    ).map(() => undefined);
  },

  async checkActiveCall(channelId: string) {
    return (
      await fetchWithToken<CallActiveResponse>(
        `${host}/call/${channelId}/active`,
        { method: 'GET' }
      )
    ).map(
      // safeFetch returns {} for 204 (no Content-Type header)
      (data) => ('callId' in data ? (data as CallActiveResponse) : null)
    );
  },

  async getActiveCalls() {
    return (
      await fetchWithToken<ActiveCallsResponse>(`${host}/call/active`, {
        method: 'GET',
      })
    ).map((response) => response.calls ?? []);
  },

  /** The signed-in person's recording choices for the calls they own. */
  async getRecordingSettings(signal?: AbortSignal) {
    return await fetchWithToken<CallRecordingSettings>(
      `${host}/call/settings`,
      {
        method: 'GET',
        signal,
      }
    );
  },

  /** Save recording choices for calls the person starts from now on. */
  async setRecordingSettings(settings: CallRecordingSettings) {
    return await fetchWithToken<CallRecordingSettings>(
      `${host}/call/settings`,
      {
        method: 'PUT',
        body: JSON.stringify(settings),
      }
    );
  },

  /**
   * `POST /call/record/{id}/recording/stop`: the call's owner stops recording
   * and transcribing the rest of a live call. What was recorded is kept.
   */
  async stopCallRecording(callId: string) {
    return await fetchWithToken<CallRecordingStopped>(
      `${host}/call/record/${callId}/recording/stop`,
      { method: 'POST' }
    );
  },

  /**
   * `POST /call/record/{id}/recording/resume`: the call's owner resumes the
   * live call's stopped recording and transcription from now on.
   */
  async resumeCallRecording(callId: string) {
    return await fetchWithToken<CallRecordingResumed>(
      `${host}/call/record/${callId}/recording/resume`,
      { method: 'POST' }
    );
  },

  /**
   * `POST /call/record/{id}/recording/discard`: the call's owner stops the
   * live call's recording and deletes everything it recorded, transcript
   * included, for everyone. STUB(call-recording-discard).
   */
  async discardCallRecording(callId: string) {
    return await fetchWithToken<CallRecordingDiscarded>(
      `${host}/call/record/${callId}/recording/discard`,
      { method: 'POST' }
    );
  },

  async getCallRecord(callId: string) {
    return (
      await fetchWithToken<CallRecord>(`${host}/call/record/${callId}`, {
        method: 'GET',
      })
    ).map((result) => result);
  },

  /**
   * `POST /call/record/{id}/share-with-team/toggle`: flips the live call's
   * share-with-team toggle and returns the new value. The toggle becomes
   * canonical team sharing (view for the creator's team) when the call is
   * archived; archived calls answer 409 and are shared through the entity share policy.
   */
  async toggleShareWithTeam(callId: string) {
    // fetchWithToken requires T extends ObjectLike, but this endpoint returns a
    // primitive JSON boolean. response.json() parses it correctly at runtime;
    // we only need to satisfy the generic constraint.
    const result = await fetchWithToken<Record<string, never>>(
      `${host}/call/record/${callId}/share-with-team/toggle`,
      { method: 'POST' }
    );
    return result.map((r) => r as unknown as boolean);
  },
};
