export * from '../../../../../features/scheduling/queries/source';

export function usePersonalBookingProfile() {
  return {
    profile: { isSuccess: false, isPending: true, data: undefined },
    canTakeBookings: () => undefined,
  };
}
