import { createSignal, onCleanup } from 'solid-js';
import { deviceTimeZone } from './core/time-zone';

/**
 * The device's zone, read again when the OS reports a time zone change or the
 * app comes back to the foreground after traveling.
 */
export function createDeviceTimeZone() {
  const [zone, setZone] = createSignal(deviceTimeZone());
  const refresh = () => setZone(deviceTimeZone());
  window.addEventListener('timezonechange', refresh);
  window.addEventListener('focus', refresh);
  document.addEventListener('visibilitychange', refresh);
  onCleanup(() => {
    window.removeEventListener('timezonechange', refresh);
    window.removeEventListener('focus', refresh);
    document.removeEventListener('visibilitychange', refresh);
  });
  return zone;
}
