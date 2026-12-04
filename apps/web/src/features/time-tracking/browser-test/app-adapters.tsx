import type { JSX, ParentProps } from 'solid-js';
import type { EntryPerson } from '../components/entry-list';

// The app's pill, over the fixture: its provider, person and timer count come
// from here, and its flags from the page's `?off=<flag key>,…`, which turns
// those off and leaves every other flag on.

export const VIEWER = 'macro|viewer@example.com';

export const ENTRY_PERSON: EntryPerson = {
  avatar: () => <span class="block size-4 rounded-full bg-ink-muted" />,
  name: (userId) => (userId === VIEWER ? 'Ada Example' : 'Ben Example'),
};

/** The fixture supplies time tracking's capabilities around every surface. */
export function TimeTrackingProvider(props: ParentProps): JSX.Element {
  return <>{props.children}</>;
}

export function TaskTimerCount(): JSX.Element {
  return null;
}

const OFF = (new URLSearchParams(location.search).get('off') ?? '').split(',');

export function useFeatureFlag(flag: string | { key: string }) {
  const enabled = !OFF.includes(typeof flag === 'string' ? flag : flag.key);
  return () => ({ enabled, loading: false, payload: undefined });
}

export function ShowFeatureFlag(props: { children: JSX.Element }) {
  return <>{props.children}</>;
}

export function PosthogProvider(props: ParentProps) {
  return <>{props.children}</>;
}

export function usePosthog() {
  return undefined;
}
