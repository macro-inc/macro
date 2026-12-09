import { clearDevtoolsEvents, registerDevtoolsSource } from '@app/lib/devtools';
import { installConsoleTap, LOGS_SOURCE } from '@app/lib/devtools/console-tap';

/**
 * The source `logs`: what the app writes to the console, its `Telemetry`
 * logs, and its uncaught errors.
 */
export default function install(): () => void {
  const unregister = registerDevtoolsSource({
    id: LOGS_SOURCE,
    title: 'Logs',
    bufferSize: 2000,
    actions: {
      clear: () => {
        clearDevtoolsEvents(LOGS_SOURCE);
        return null;
      },
    },
  });
  // On a visit that devtools was left on for, the startup entry has installed
  // the tap already, and this returns that tap's cleanup.
  const removeTap = installConsoleTap();

  return () => {
    removeTap();
    unregister();
  };
}
