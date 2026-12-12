/**
 * Keeps the agent "online" in Macro. Presence is a live websocket to the
 * connection gateway, kept by a text "ping": the gateway drops a connection
 * after 60s without one. Reconnects forever, with a doubling wait that starts
 * over only after a connection that lasted a minute.
 */
export type Socket = {
  readonly send: (data: string) => void;
  readonly isOpen: () => boolean;
  readonly onOpen: (handle: () => void) => void;
  readonly onClose: (handle: (code: number, reason: string) => void) => void;
};

const firstWait = 1_000;
const longestWait = 60_000;
const pingEvery = 25_000;
/**
 * How long a connection must last before a drop starts the wait over: one
 * the gateway accepts and then closes at once (auth refused after the upgrade,
 * a deploy) keeps doubling the wait instead of reconnecting every second.
 */
const healthyAfter = 60_000;

/** The wait after a drop: double, capped at a minute. */
export const nextWait = (wait: number): number =>
  Math.min(wait * 2, longestWait);

export const stayOnline = ({
  open,
  log,
  ping = pingEvery,
  onOnline = () => {},
  schedule = (run, after) => void setTimeout(run, after),
  now = Date.now,
}: {
  /** Opens a socket to the gateway as the agent. */
  readonly open: () => Socket;
  readonly log: (entry: object) => void;
  readonly ping?: number;
  /** Told each time the socket opens. */
  readonly onOnline?: () => void;
  /** Runs `run` after `after` ms. Tests pass their own. */
  readonly schedule?: (run: () => void, after: number) => void;
  /** The time in ms, to tell how long a connection lasted. */
  readonly now?: () => number;
}): void => {
  let wait = firstWait;
  const connect = (): void => {
    const socket = open();
    let pinging: ReturnType<typeof setInterval> | undefined;
    let openedAt: number | undefined;
    socket.onOpen(() => {
      openedAt = now();
      log({ presence: 'online' });
      onOnline();
      socket.send('ping');
      pinging = setInterval(() => {
        if (socket.isOpen()) socket.send('ping');
      }, ping);
    });
    socket.onClose((code, reason) => {
      clearInterval(pinging);
      log({ presence: 'offline', code, reason });
      if (openedAt !== undefined && now() - openedAt >= healthyAfter)
        wait = firstWait;
      schedule(connect, wait);
      wait = nextWait(wait);
    });
  };
  connect();
};
