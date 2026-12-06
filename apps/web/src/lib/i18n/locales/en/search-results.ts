export default {
  // Section headings in a list's search results.
  featuredResults: 'Featured Results',
  bestMatches: 'Best Matches',
  moreResults: 'More Results',
  searching: 'Searching...',
  loadingMore: 'Loading more...',
  clearSearch: 'Clear search',
  goToResults: 'Go to results',
  // Ends the list when a load read several pages without a match and more
  // remain; pressing it reads on.
  searchFurther: 'No matches in the next pages. Search further',
  // Under Search's best matches: the other chats whose name matches.
  moreChats: {
    one: '{{count}} more chat',
    other: '{{count}} more chats',
  },
  // The Search view's state when a typed search lists nothing.
  noResultsFor: 'No results for “{{query}}”',
  documentation: 'Documentation',
  noResultsHint:
    'Search across messages, documents, tasks, and more. Try a different query or broaden your filters.',
  waitsLeftOut: 'Words after a minus are left out. Add a word to search for.',
  waitsSender: 'A search by sender needs a word to search for.',
  waitsUnfinished: 'Finish the filter, or add a word to search for.',
  // Two operators as typed, such as from:me and assignee:me, that apply to
  // no kind of item in common.
  operatorsApart: '“{{first}}” and “{{second}}” find different kinds of items.',
  noTagNamed: 'No tag named “{{name}}”.',
  noChannelNamed: 'No channel named “{{name}}”.',
  // `in:` without `#` names a channel or a mail label, and named neither.
  noChannelOrLabelNamed: 'No channel or label named “{{name}}”.',
  noInboxNamed: 'No inbox named “{{name}}”.',
  noPersonNamed: 'No person named “{{name}}”.',
  // An address still being typed after assignee: or author:.
  notAnAddress: '“{{name}}” isn’t an address.',
  didYouMean: 'Did you mean {{name}}?',
  // A Mail folder the search index never holds (`in:trash`), and the action
  // that opens it in Mail.
  unsearchedFolder: 'Search doesn’t reach {{folder}}',
  openFolder: 'Open {{folder}}',
  // Where a result at no folder lives, shown when another result of its name
  // lives elsewhere.
  myFiles: 'My Files',
  sharedWithMe: 'Shared with me',
  // A result's matching passages, folded under its name.
  showMatches: {
    one: 'Show {{count}} match',
    other: 'Show {{count}} matches',
  },
  // Under a result's first matching passage: its other matches, folded.
  moreMatches: {
    one: 'Show {{count}} more match',
    other: 'Show {{count}} more matches',
  },
};
