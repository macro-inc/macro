import {
  type Accessor,
  createContext,
  type ParentProps,
  useContext,
} from 'solid-js';
import type { BookingAccount } from '../core/booking-account';
import type {
  Booking,
  BookingAttendance,
  SchedulingMember,
  SchedulingProfile,
  SchedulingScope,
} from '../core/types';

export type SchedulingSource = {
  profile: Accessor<SchedulingProfile | undefined>;
  bookings: Accessor<Booking[]>;
  loading: Accessor<boolean>;
  error: Accessor<string | undefined>;
  saving: Accessor<boolean>;
  save: (profile: SchedulingProfile) => Promise<void>;
  approve: (id: string) => Promise<void>;
  cancel: (id: string) => Promise<void>;
  loadInsights: (from: string, to: string) => Promise<Booking[]>;
  setAttendance: (id: string, attendance: BookingAttendance) => Promise<void>;
  reload: () => void;
};
export type SchedulingCapabilities = {
  scopes: Accessor<SchedulingScope[]>;
  members: Accessor<SchedulingMember[]>;
  /** Connected accounts the user's personal links can book on, primary first. */
  bookingAccounts: Accessor<BookingAccount[]>;
  /**
   * Whether the user has connected a calendar their personal links can book
   * on; undefined while that loads. Their booking page starts only then.
   */
  canTakeBookings: Accessor<boolean | undefined>;
  calendarError?: Accessor<string | undefined>;
  /** Start connecting a calendar account. */
  connectCalendar: () => void;
  userId: Accessor<string>;
  createSource: (
    scope: Accessor<SchedulingScope>,
    range: Accessor<{ from: string; to: string }>,
    loadBookings?: Accessor<boolean>
  ) => SchedulingSource;
  /** Rejects when nothing was copied; `silent` skips the success toast. */
  copyLink: (
    profile: SchedulingProfile,
    slug?: string,
    options?: { silent?: boolean }
  ) => Promise<void>;
  link: (profile: SchedulingProfile, slug?: string) => string;
  openTeamSettings: () => void;
  manageBooking: (id: string) => Promise<void>;
  createBookingLinkWithAgent: (scope: SchedulingScope) => Promise<void>;
};
const Context = createContext<SchedulingCapabilities>();
export function SchedulingProvider(
  props: ParentProps<{ value: SchedulingCapabilities }>
) {
  return (
    <Context.Provider value={props.value}>{props.children}</Context.Provider>
  );
}
export function useScheduling() {
  const value = useContext(Context);
  if (!value) throw new Error('SchedulingProvider is required');
  return value;
}
