// Imported first by `index.tsx`: a connector callback's session and one-time
// code leave the address bar before telemetry, analytics or the router can
// read the URL.
import { captureConnectorCallback } from './callback-params';

captureConnectorCallback();
