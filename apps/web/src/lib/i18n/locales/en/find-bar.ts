export default {
  // The find bar's button that takes what was typed to Search, scoped to the
  // place being searched: "Search in #design".
  searchIn: 'Search in {{scope}}',
  // The find bar's count when what is typed matches nothing.
  noMatches: 'No matches',
  // The find bar's count once a match is chosen: "3 of 41", or "3 of 50+"
  // while more pages of matches exist.
  matchPosition: '{{index}} of {{count}}',
  // Under the count, for matches the server can't search, such as an
  // attachment's name: they were found in the messages loaded on screen.
  loadedOnly: {
    one: '{{count}} match only in loaded messages',
    other: '{{count}} matches only in loaded messages',
  },
  // Cmd+G and Cmd+Shift+G in the find bar's field.
  nextMatch: 'Next match',
  previousMatch: 'Previous match',
};
