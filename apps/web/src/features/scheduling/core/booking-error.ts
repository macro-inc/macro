/** A request rejected before a reservation was accepted. */
export class BookingRejectedError extends Error {}

/** A reschedule the host's calendar refused; the booking kept its time. */
export class RescheduleRefusedError extends Error {}

/**
 * Why a booking receipt could not be shown: its link names no booking a
 * guest can open, or the read never got an answer it could use.
 */
export type ReceiptFailure = 'invalid-link' | 'unreachable';
