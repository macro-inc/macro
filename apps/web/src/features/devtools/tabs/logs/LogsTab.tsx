import type { DevtoolsClient, DevtoolsEvent, Json } from '@app/lib/devtools';
import { LOGS_SOURCE } from '@app/lib/devtools/console-tap';
import { writeClipboardData } from '@core/util/dataTransfer';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui';
import { type Accessor, createSignal } from 'solid-js';
import { type EventColumn, EventTable } from '../../components/EventTable';

const asText = (value: Json) =>
  typeof value === 'string' ? value : JSON.stringify(value);

/**
 * One line for a logs event: the `message` of a `telemetry` or `uncaught`
 * event, or the arguments of a `console` call. Empty for data in another
 * shape, which a capture file can hold.
 */
function logMessage(data: Json | undefined): string {
  if (data === null || typeof data !== 'object' || Array.isArray(data))
    return '';
  if (data.message !== undefined) return asText(data.message);
  return Array.isArray(data.args) ? data.args.map(asText).join(' ') : '';
}

const COLUMNS: EventColumn[] = [
  {
    header: 'Message',
    class: 'w-auto min-w-0 flex-1',
    cell: (event) => logMessage(event.data),
  },
];

/** Copies the rows as JSON, oldest first, as a log reads. */
function CopyRows(props: { rows: Accessor<DevtoolsEvent[]> }) {
  // The rows that the last copy tried, and whether the clipboard took them.
  // New rows or another filter make the button offer a copy again.
  const [last, setLast] = createSignal<{
    rows: DevtoolsEvent[];
    copied: boolean;
  }>();

  const copy = async () => {
    const rows = props.rows();
    const copied = await writeClipboardData({
      'text/plain': JSON.stringify([...rows].reverse(), null, 2),
    });
    setLast({ rows, copied });
  };
  const label = () => {
    const shown = last();
    if (shown?.rows !== props.rows()) return 'Copy as JSON';
    return shown.copied ? 'Copied' : 'Copy failed';
  };

  return (
    <Button
      variant="ghost"
      size="xs"
      onClick={() => fireAndForget(copy(), 'devtools')}
    >
      {label()}
    </Button>
  );
}

/**
 * What the app logged: console calls, `Telemetry` logs and uncaught errors,
 * also from before the window opened.
 */
export default function LogsTab(props: { client: DevtoolsClient }) {
  // The source keeps the cleared logs otherwise, and shows them again when
  // the tab next mounts. A capture file has no source to clear.
  const clearSource = () => {
    if (props.client.kind === 'file') return;
    fireAndForget(props.client.act(LOGS_SOURCE, 'clear'), 'devtools');
  };

  return (
    <EventTable
      client={props.client}
      source={LOGS_SOURCE}
      name={{ header: 'Kind', class: 'w-20 flex-none' }}
      columns={COLUMNS}
      toolbar={(rows) => <CopyRows rows={rows} />}
      onClear={clearSource}
    />
  );
}
