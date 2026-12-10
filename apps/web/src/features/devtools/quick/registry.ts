/**
 * Quick controls: buttons in the devtools window and its pill that run one
 * action of a devtools source, so the user need not open the source's tab.
 * A source offers its controls in `controls/<source>.ts`.
 */
import type { DevtoolsClient, Json } from '@app/lib/devtools';
import { ResultAsync } from 'neverthrow';

/** One quick control: a button that runs one action of its source. */
export type QuickControl = {
  /** Unique within its source. */
  id: string;
  label: string;
  /** Whether a toggle is on. A plain action has none. */
  on?: boolean;
  /** The source action that a click runs, and its argument. */
  action: string;
  args?: Json;
  /** Shown until the user customizes. */
  default?: boolean;
  /** Shown also when the user did not choose it: it matters now. */
  always?: boolean;
};

/** What one source offers. `controls/<source>.ts` default-exports one. */
export type QuickSource = {
  /** The id of the devtools source that the controls read and act on. */
  source: string;
  /** Place among the sources, lowest first: capture 20, flags 30. */
  order: number;
  /** The controls for the source's snapshot. None when it does not parse. */
  controls: (snapshot: Json) => QuickControl[];
};

/** A control as the row gets it. Its `id` is `<source>:<id>`, unique among all. */
export type OfferedControl = QuickControl & { source: string };

/** Every `controls/<source>.ts`, lowest `order` first. */
export const QUICK_SOURCES = Object.values(
  import.meta.glob<{ default: QuickSource }>('./controls/*.ts', { eager: true })
)
  .map((module) => module.default)
  .sort((a, b) => a.order - b.order);

/**
 * The controls that `sources` offer for the client's snapshots now. A source
 * that the client lacks, or whose snapshot fails, offers none.
 */
export async function offeredControls(
  client: DevtoolsClient,
  sources: QuickSource[] = QUICK_SOURCES
): Promise<OfferedControl[]> {
  const offered = await Promise.all(
    sources.map(async ({ source, controls }) => {
      const read = await ResultAsync.fromPromise(
        client.snapshot(source),
        (error) => error
      );
      return controls(read.unwrapOr(null)).map((control) => ({
        ...control,
        source,
        id: `${source}:${control.id}`,
      }));
    })
  );
  return offered.flat();
}
