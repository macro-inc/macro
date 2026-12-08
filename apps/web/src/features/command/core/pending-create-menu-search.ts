let pendingSearch = '';

export function clearPendingCreateMenuSearch() {
  pendingSearch = '';
}

export function bufferCreateMenuSearchKey(key: string) {
  if (key === 'Backspace') {
    pendingSearch = pendingSearch.slice(0, -1);
  } else if (key.length === 1 && key !== '/') {
    pendingSearch += key;
  }
}

export function takePendingCreateMenuSearch(): string {
  const search = pendingSearch;
  clearPendingCreateMenuSearch();
  return search;
}
