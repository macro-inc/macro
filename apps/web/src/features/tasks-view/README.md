# Task status metadata

Pass the list-owned status-category snapshot into row due-date rendering so
completed and canceled categories suppress overdue warnings without per-row reads.

Keep pull-request link inputs cached independently of status categories. Reproject
closed-state ordering and priority on catalog changes without refetching links.

Validate status-column drops with the same selectable options as property editors;
retain unsupported status columns for reading, not as assignment destinations.
