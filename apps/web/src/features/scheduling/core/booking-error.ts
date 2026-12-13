/** A settings refusal that the editor can associate with a field. */
export class BookingSettingsError extends Error {
  constructor(
    readonly rule: string,
    message: string
  ) {
    super(message);
  }
}

/** A request rejected before a reservation was accepted. */
export class BookingRejectedError extends Error {}

/**
 * A booking or new time refused because the time is no longer free: someone
 * took it first, or its day filled up.
 */
export class TimeTakenError extends Error {}

/** A reschedule the host's calendar refused; the booking kept its time. */
export class RescheduleRefusedError extends Error {}

/**
 * Why a booking page or receipt could not be shown: its link names nothing a
 * guest can open, or the read never got an answer it could use.
 */
export type LinkFailure = 'invalid-link' | 'unreachable';
