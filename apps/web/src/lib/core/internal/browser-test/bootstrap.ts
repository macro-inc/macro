import 'prismjs';
import { fireAndForget } from '@core/util/fireAndForget';

// Load Prism before the shared rich-reference graph evaluates language modules.
fireAndForget(
  new URLSearchParams(location.search).has('call-sharing')
    ? import('./call-sharing-fixture')
    : import('./fixture'),
  'contacts'
);
