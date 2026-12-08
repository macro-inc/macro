// Imported first by `index.tsx`: takes a connector callback's bearer values
// out of the address bar before anything can read or report the URL.
import { captureConnectorCallback } from './connector-callback';

captureConnectorCallback();
