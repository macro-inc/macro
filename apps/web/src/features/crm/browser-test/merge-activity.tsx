import '@app/index.css';
import { render } from 'solid-js/web';
import { ActivityTimelineRow } from '../../activity/components/activity-timeline-row';
import type { FeedEntry } from '../../activity/core/collapse-runs';
import { applyTheme } from '../../theme/utils/themeUtils';

// A person's Activity as their details panel shows it, at the panel's width:
// a merge of a namesake, whose line names the address that tells them apart.
applyTheme('Macro Light');
document.documentElement.dataset.touchDevice = String(
  matchMedia('(pointer: coarse)').matches
);

const merge: FeedEntry = {
  kind: 'single',
  event: {
    id: 'event-merge',
    actorId: 'user-a',
    entityId: 'contact-kept',
    entityType: 'user',
    occurredAt: new Date(Date.now() - 60_000).toISOString(),
    action: {
      kind: 'record-merged',
      merged: [
        {
          id: 'contact-namesake',
          name: 'Robin Okafor (r.okafor.namesake@mail.example.com)',
        },
      ],
      dropped: [],
    },
  },
};

render(
  () => (
    <main class="min-h-dvh bg-panel p-4 text-ink">
      <section
        aria-label="Activity"
        class="w-full max-w-80 rounded-lg border border-edge-muted p-2"
      >
        <ActivityTimelineRow entry={merge} actorName="You" compact />
      </section>
    </main>
  ),
  document.getElementById('root')!
);
