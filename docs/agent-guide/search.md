# Search

## Search

Sidebar `Search` button → `/app/search` with a focused query box. The sidebar and
`/` open it empty every time, as the phone dock does, unless a split already
shows Search: that split comes forward as it is, with the keyboard, also from
Command K's Go to Search (`destinationTakesKeyboard`). Back still returns to
an earlier search, and Shift opens another empty one beside. Until you type,
desktop Search lists nothing and shows its empty state, which points to `⌘K`
(Ctrl+K elsewhere) for the command menu. Results (led by a `Best Matches` group)
filter live as you type; no Enter needed. `Ctrl+K` is usually faster for
jump-to-entity; `/` opens workspace search when no editor is focused.

Typed search is behind the `enable-search-operators` flag: on in dev and local
builds, the Experimental Features cohort in production. With it off, the Search
view shows its facet filter row under the header instead (`Type`, then the
picked type's facets, and `Tags`; `F` opens `Type`). Every chip is in the Tab
order and opens from `Enter` or `Space`, and from a click with no pointer press
before it (as assistive tech sends): Type's menu at its first item, the others'
pickers with their search field focused. Focus comes back to the chip
when it closes, and after a keyboard clear empties it. Its buttons carry
`data-owns-enter`, so `Enter` there never opens the highlighted result, and
take their hover tint on keyboard focus (as Button's row variant does), since
`ButtonGroup.Button` hides its outline. `ArrowDown` on a chip
moves the list, as from anywhere in the pane. On touch the header holds
an **Open search filters** button whose drawer has the same facets. The app
doesn't read operators in the field then: it draws, suggests and tips none and
sends the text as typed, which the search service still parses. A tag or a
Command K category opens Search on that filter. The rest of this section
describes the flag on.

Whether or not typed search is on, the field's x clears it and leaves the
cursor in it, and going Back to a search restores the field as it was, @mention
pills included. In this field, find in a channel and Command K's **Search
for**, `;` types a semicolon: the field offers people but no snippets menu.

The field holds the whole search: there is no filter row. Filters are typed as
operators, the search service's (`type:task`, `status:in_progress`,
`priority:high`, `assignee:me`, `author:`, `tag:`, `inbox:`, `in:#channel`,
`in:<name>`, `from:me`, an address or a name) and Mail's (`subject:`, `is:unread`,
`in:inbox`); `OR`, in any case, between two of the same service operator joins them (Mail's never join),
and a repeated `type:`, `status:` or `priority:` joins as alternatives
(`type:task type:doc`). Anywhere else `OR` is no search word (the service
drops it unless no other word is left, as in `OR -draft`), so `tea OR coffee`
matches both words and no result marks "or"; find in a channel and chat names
keep it inside the phrase they match (`more or less`). Typed in quotes
(`"OR"`, `“or”`) it is a word to find, joins nothing, and channel names keep
it (`split_operator_terms`, `splitOperatorTerms`). So is any term typed in
quotes from its start: `"from:me"`, `“type:doc”` and `"-plan"` are searched
as text, never drawn, read as an operator or left out, in Search, Mail and a
channel's find bar; a quote after an operator's name or a minus
(`tag:"team offsite"`, `-"team lunch"`) still holds its value or phrase. `type:` also takes plurals, the Search view's names
(`tasks`, `documents`, `mail`), `event(s)` and `meeting(s)` for calendar
events (offered by the name being typed: `type:mee` offers `type:meeting`)
and Drive's file types (`type:pdf`, `type:md`, `type:video`,
`type:snippet`), which narrow to documents of that
file type; one beside `type:task`, `snippet` or `skill` sends nothing
(`typesConflict`). `status:` takes the shown names (`status:in progress`,
`status:In Review`) and `done`, `todo`, `open`. A tag or channel name with
spaces that the field's lookup knows reads whole unquoted (`tag:team
offsite`, `SearchOperatorKnownNames`), drawn whole and sent quoted. A name
after `from:`, `assignee:` or `author:` (`assignee:ana`, `from:"ana lima"`)
names the people in the person's contacts and team it names by word starts,
any of them, by the server's rule: the service resolves it, and the web asks
the same rule (`contactsNamedBy`, `useNamedPeople`) for operators alone,
which wait while a name's answer is coming. In the universal input a name
typed into **Search for** searches the same way, while a person the extraction
names that the directory matches to no one or to several holds the search.
`from:` names who sent it on every kind with a sender (channel messages, call
segments, the organizer of a calendar event, and mail from that address, or
from a sender of that name; `from:me` is mail from any of the person's own
inboxes, and events organized from any of them or that the person made on a
Google group calendar (a team or other secondary calendar,
`…@group.calendar.google.com`) one of them can edit; never an event a
colleague made there, nor a colleague's own calendar shared with edit
rights). `me` and addresses joined by `OR` reach mail from any of them,
beside `type:email` too (`from:bo@example.com OR from:me`); with a name
among them mail drops out. Beside a calendar type
(`type:meeting from:me`, `author:me type:event`) `author:` means the
organizer too, so the field draws both as operators there; with no type
`author:` still means a task's creator, unless another operator applies to no
task: `from:me author:me` finds the events the person organized. Operators
that share no kind of item, a `type:` among them or not (`from:me
assignee:me`, `status:open from:me`, `type:task from:me`), are all drawn and
find nothing, and the empty state says `“from:me” and “assignee:me” find
different kinds of items.` (`searchOperatorsApart`), ahead of a name among
them that names nothing; people's names beside them are not looked up. When
every two share a kind but all of them none, it names the first operator
that leaves the others none, beside the ones before it that leave it none
(`“status:open OR status:missed from:me” and “author:me”`, without a
`tag:` beside them). Search for in `Cmd+K` takes them without a word.
`in:<name>`
without a `#` the channel called that and the Mail label, each kind by its
own filter; Mail's views, the Mail field's own search and a single `-from:`
beside `type:email` keep Mail's meaning, while a `-from:` joined by `OR`
there leaves out each of its senders (`type:email -from:bo@example.com OR
-from:me`). Find in a channel reads people by
address or `me` only; a name there finds nothing yet. A
`tag:` or `in:#` value named by an emoji alone (`tag:🔥`) is an operator, and a
tag or channel name is typed with its own double quotes left out. Pasted
or dropped text goes in as plain words on one line, its formatting dropped and
its line breaks as spaces, and formatting shortcuts such as Cmd/Ctrl+B do
nothing there, so the query searched is the text the field shows. A field that
reads operators checks no spelling (`spellcheck="false"`), so `type:task` or an
address isn't underlined as misspelled; phone Search checks spelling again
while it holds a draft. Find in a channel and Command K's
**Search for** share the field. The field draws every whole operator in the accent colour and offers operator
names, then their values (types, statuses, priorities, `me` and people, the
person's tags, inboxes, and channels and DMs, a DM by the other person's name as `in:#"Ana Lima"`), under it as they are typed: arrow keys
move the highlight and leave the cursor where it is, Enter, Tab or a click writes
the highlighted row, and Escape hides them until the next edit. As in Mail's
field, every edit counts, the same text typed again included: the rows come
back after Escape and open with none highlighted. Focus coming back to the
field also opens them unhighlighted, but leaves rows hidden with Escape
hidden. In the Search view Escape never clears: it closes open rows (or the
@ people menu), then leaves the field for the results with what is typed
kept (`leaveToResults`, which focuses the split's panel without moving its
highlighted row). The clear button (tooltip **Clear**, with ⌘⌫ on a Mac) and,
on a Mac, Cmd+Backspace clear the whole field as one edit that Cmd+Z in the field
undoes (`clearCommand`, a hotkey on a scope of the field's box with
`TOKENS.soup.clearSearch`, which Command K lists as **Clear search** on every
system; elsewhere Ctrl+Backspace keeps deleting a word). The key clears only
while focus is in the field or on its clear button, since the scope stays
active when focus drops to the page (Enter) or moves to the sidebar rail.
Command K's **Search for** and find in a channel keep their own Escape. The rows offer no value the search
already names: no kind or file type for `type:`, by any of its names (beside
`type:meeting`, no `type:calendar`), and no person or tag it already has, whatever
its case or quotes (beside `from:me`, neither `from:me` nor the addresses of
the inboxes the person owns; someone who shared their inbox with the person
is still offered, as `from:me` leaves that inbox out), on desktop and phone
alike. Inside a box that scrolls
(Command K's card) the rows take the room left below the field and scroll
within it, keeping the highlighted row in view while the field stays put; when
less than about three rows' room is left, the card scrolls to the highlighted
row instead. The Search view lists them above the results, as Mail lists its
own (`suggestionsHost`, a slot `SoupView` keeps between its header and the
list), so they move the results down rather than cover them; in a split too
short for all of them they take the room left below the header and scroll,
keeping the highlighted row in view. A press or tap in the
results takes focus from the field before its click; the rows stay until that
click is over, so it lands on the result that was pressed. With
no row highlighted, Enter and
Tab write the first row while an operator is still being typed (`assignee:pi`,
`type:`); a plain word, or an operator typed whole beside a longer one
(`tag:launch` beside `launch-plan`, quoted or not), is searched as typed, and
Tab moves on. ArrowUp with no row highlighted goes round to the last row, as
Command K's list does, so a plain arrow never moves the cursor while rows are
open (in find in a channel too); ArrowUp on the first row goes back to none.
Past the last row ArrowDown goes on to the results; an ArrowDown or Tab the
rows don't take closes them, and they come back when focus returns to the field. In the Search
view that ArrowDown lands on the first result, as Mail's field does (the list's
go-to-first, `TOKENS.entity.jump.home`), and stays in the field when there is
none (with suggestions open, they stay open). When Best Matches change as
results arrive, or once a new search's rows land led by another item (the last
search's rows stay on screen while it loads, so its top row took the focus
when the search changed), focus goes back to the top row only while it is still
on the row the list put it on and the keyboard isn't in the list
(`createFirstRowFocus` and its `regroupOn` in `soup-view/first-row-focus.ts`); a
row the person arrowed to (the first one included) or pointed to keeps it, and
rows that reorder later, as live rows do, leave the focus on its item. In the
Command K **Search for** field the open rows take these keys before its
results and its Escape, which closes the rows rather than the menu; in find in
a channel the rows keep the arrows and the find bar steps matches only once
they are closed. As in Mail, a plain word
offers the filter it stands for first (`tasks` gives `type:task`, also `email`,
`docs`, `unread`), and a name typed at the end (up to three words, the last of
three letters or more, digits allowed) offers `from:` and `assignee:` for
everyone it names, whole names first and then in the people source's order; a
picked row writes over the whole name, and Enter alone still searches the
words. Mail's field reads names the same way
(`components/view-shell/trailing-name.ts`); no name is read inside an open
phrase quote, or from a last word without a letter.
After `assignee:`, `author:` or `from:`, the words that follow go on with the
value while they still start words of someone's name (`assignee:Pine Martin`)
and are search words once they don't (`assignee:pine budget`); a whole `me`
never goes on. Enter and Tab take the top person row for such a value, as for
any operator still being typed. A finished
operator offers nothing, whatever its case (`TYPE:DOC`). Channels or DMs of
one name are told apart by their other members, or their team; in the Search
view a pick binds `in:#` to that one channel (a later pick for the same token
replaces it), and the rows stay listed when the name is typed whole. Command
K's **Search for** and phone Search write the name, which searches all of
them, and close the rows once it is typed whole.
Hovering the info button beside the `Search` title lists eight operators with
what each finds, and pressing it (or `All search operators`) opens the docs'
`#search-operators` section; on touch, the empty bottom field has an info
button beside the X that opens the same list as a `Search tips` sheet. With words beside them the
service reads the operators; operators alone (`assignee:me`) list through the
view's feed with the filters they set, each tag group (`tag:a OR tag:b tag:c`)
joined to the feed's query as its own any-of tag filter. The feed leaves
calendar events out of a query that names no event (`compileToAst`), so the
calendar type's seed excludes the NIL id (`search-query.ts`): `type:calendar`
alone, beside another `type:`, or as the filter row's Calendar type lists
events in the Search view, phone Search and the universal input's search
draft, which all join the operators to the Search preset before compiling. A
tag, alone or beside them, leaves them out, because the calendar leg checks a
tag by reading every item's properties, and the Search preset shuts them
while calendar search is off. The names the client
resolves itself (channels from Quick Access, tags, inboxes) narrow only the
feed; the service's results keep every kind the operators reach
(`searchResultIndexes`), so a channel search lists them while the channel list
is still loading. While a kind of name is still loading (the lookup's
`pending`), an operator alone whose name reaches none of them waits
(`namesPending`): the feed isn't asked and the view shows loading rather than
No results, on desktop, phone and embedded search, and an `in:` name alone
waits to know whether it names a channel. Channels load slowest on a new
device, where the cache sync can take a minute or more: a channel name the
list doesn't have yet reads every joined channel's name from the server
(`walkCurrentJoinedChannels` in `queries/channel/joined-names.ts`, span
`search.channel_names.read`), once per account and login
(`channelKeys.joinedNames`, which login resets) and per stretch of loading,
and once that answers a name it lacks is missing. An `in:` name alone
goes to the service, which searches the mail it reaches (`in:travel`), and
so does a sender alone, which also lists their channel messages, the
call segments they spoke and the events they organized, newest first
(`from:me`, `type:channel from:me`, `type:calendar from:me`,
`in:#launch from:me`, with minus words or not); an `in:` name alone that is one of the person's
channels lists through the feed as `in:#` alone does, without its Mail label
(`searchServiceText`). A name that is one of Mail's views is that view first:
`in:inbox` stays Mail's Inbox beside a channel named Inbox, which `in:#Inbox`
names, and the suggestions offer. A minus before a word or quoted phrase
(`budget -draft`) leaves out every result holding it, the name matches below
included; minus words alone wait for a word, as an operator still being typed
does, unless the search is of email alone. Opening Search on a tag writes
`tag:`, a Command K category writes `type:`, the universal input writes its extracted
filters as operators, and clicking a tag on a Search result adds `tag:`.

A typed search that lists nothing shows `No results for “…”` with what was
typed, never the empty-field copy (`soup-view/search-empty-state.tsx`). A
search that includes mail and whose last `in:` names Trash or Spam (read
with Mail's `parseEmailSearch`, so a later `in:` wins and `-in:trash`
changes nothing; `type:task in:trash` reads it as a word, as the service
does) says `Search doesn’t reach Trash` instead, with `Open Trash` opening
Mail on that tab (`openWithSplit` with Mail's tab search, as the sidebar's
Sent item does): a Mail split already open takes the folder, with Shift
too, and otherwise Shift opens Mail beside Search. An
operator that names no tag, channel or inbox, an `in:` without `#` that
names no channel, no tag and none of the inboxes' labels of any type, as
the service matches it (`No channel or label named`, asked only once the
labels and tags load; the fix offers labels people made and tags as
`in:name`, which also reaches a channel of that name, and offers channels
only when the search lists them and labels and tags only when it searches
mail), a person's name after `from:`,
`assignee:` or `author:` that names nobody, or an address still being typed
after `assignee:` or `author:` (`pine@`, which says it isn't an address), says
`No <kind> named "…"` and offers the closest known name as `Did you mean …?`:
a name starting with what was typed, then one holding it (three letters or
more), then one about one letter in four off; people come from the recipient
source. The empty state asks the contacts "named by" resolver (each name's
`namedPeopleQueryOptions` read, the rule the search service applies) about
every person's name in the search, beside a word or not and as many as the
search resolves, so a name that names someone is never called missing; a name
whose read failed, or past that cap, is not called missing either. A sender in
a search that reaches mail is left to Mail, which also meets senders outside
the directory by the From's name. A token the field bound to an id reads as what it stands for,
and a person on their way to `me` names nothing yet. Pressing `Did you mean …?`
rewrites that token and puts the cursor back at the end of the field. While a
kind's names are still loading (the lookup's `pending`, or a person's name
still being asked), nothing of that kind is named missing and the state keeps
its usual hint. Minus words alone, a sender search with no
word (`type:channel from:ana@example.com`), or an operator still being typed alone, say what they
wait for. While the next search waits out its debounce
and loads, the Search view keeps the last search's service results under a
`Searching…` row at the top of the list (`keepRowsWhileSearching` on the
shared search state); other views drop them as before. The kept rows stay
filtered by the operators they were found with, so changing `type:` keeps them
until the new search's rows arrive, while name matches for the new text go by
the new operators. With no rows to keep, the Search view shows `Searching…`
until rows arrive, not the generic loading block. While a new search reads on
through pages that held none of its rows, the last search's rows stay under
`Searching…` the same way, kept, until the read-on finds a row or stops short. Enter and Shift+Enter never
open a kept row (`isKeptSearchRow`, the hotkeys' `isKeptRow`): a click still
does, and the new text's own name matches are the new search's. When the new
rows land, the focus the search change put on the last search's first row (or
lost with a row that left) moves to the new first row even with the keyboard in
the list (`first-row-focus.ts`); only a row the person arrowed to keeps it.

A page can come back without a row but with a cursor (the service checked a
page of candidates and kept none, as `has:attachment` alone does when recent
mail has no attachment). The Search view reads on through such pages as Mail
does (`advanceEmptyPages` from `email-view/queries`, wired in
`soup-view-context.tsx` for the service search and for operators the feed lists
alone): up to five pages a load, after the first page and after each Load More,
while the view shows loading. A load that ends without a row while more pages
remain, or whose page fails on the way, shows `No matches in the next pages.
Search further`, in place of the empty state or at the list's end; pressing it
(click, or Enter or Space once Tab reaches it) reads up to five more. The button
carries `data-owns-enter`, so the list's Enter and Shift+Enter hotkeys leave it
to the button instead of opening the highlighted row. A list too short to
scroll reads on by itself while its rows fit, since it never reaches the scroll
end that loads the next page. `No results for "…"` shows only once the last
page is read.

A result with content hits folds them behind `Show N matches` under its name
(`Show N more matches` where a host shows the first). A search page ends where
its result budget runs out, so a result whose hits fall on both sides of that
point (an email thread's messages, a chat's name and content) comes back on
the next page too: `useSearchSoupQuery`'s `select` keeps it on its first row
and adds that page's hits to it, as one page lists an entity's hits, so Search,
Command K, phone full text and Mail count them all. A page holding only such
repeats adds no row, so the Search view reads on past it as above. A row click or Enter
opens it at its first hit (`getRowClickFallbackLocation`), as clicking that
hit does. A hosted detail (a Drive document on desktop, a call, a review)
opened at a location goes to the router with `allowDuplicate`, so when a split
already shows it (`findOpenView`) the row opens it without the hit and that
split is reused where it is; other opens hand the hit to the split holding the
result through the router's claim. Shift and a clicked hit keep their
location, and Enter passes an email's one hit as before. Shift-click and
Shift+Enter open a result beside the list, except when another split already
shows it: `openEntity` asks `paneShowing` (the split holding the result's
claim, outside the list's own, so a hosted detail and a preview inside a split
count too, which `findOpenView` can't tell from a host view) and then opens it
from the list's pane without `allowDuplicate`, so the router's claim yields to
that split as a plain click does: it keeps its route, takes the hit and comes
up, and with `focusShownPane` `openThroughRouter` gives it the keyboard on an
`activated` outcome, as `bringForward` does (other router opens that bring up
a pane leave the keyboard where it was). The split the open starts from (the list's, or the
active one for Command-K) doesn't count, so Home's preview still opens beside,
and stacked panes on touch keep opening a new pane. Email rows keep their
own rule, and channel messages and threads keep their own message target.
The author's `UserIcon` on channel-message and call rows and on a hit's
`SearchContentHitRow` passage takes `suppressClick`, as the email inbox chip
and the calendar organizer do, so a press or Shift-click on it opens what its
row opens, never a DM too; its hover card still offers `DM`. Of
the kinds Drive files (chats, folders, databases, forms, and documents other
than tasks; `FILED_TYPES`), a result at
no folder shows `My Files` or `Shared with me` only when another listed result
of those kinds and its name lives elsewhere (`rootsOfRepeatedNames`, through
the entity row's `RootLocationProvider`, which only Search supplies and only
the wide row reads); none show until the viewer is known.

`Best Matches` are the three best name matches, listed before the search service
answers: one-to-one DMs whose person matches first, then by how well the name
matches (whole name, first word, start of a word, inside a word), with group
chats after other kinds. The other matching chats fold behind an `N more chats`
row under them, which lists them in place (Enter, ArrowRight or a click) until
the text changes or `Show less` (the same row, now under the last chat, its
caret turned up and `aria-expanded`) folds them again; ArrowLeft or H on it or
on one of the listed chats folds them too, leaving keyboard focus on the last
best match. The row is not one of the list's rows: the arrow keys and j/k stop
on its button between the row above and the next (`chatsFold` in
`use-soup-navigation-hotkeys.ts`), with no row focused, so Enter presses it,
row keys act on no row and H is not Remind me there. In Search
H collapses whatever ArrowLeft would (a result's shown matches, the listed
chats) before it means Remind me, which it still means where nothing is open;
other list views keep H for tasks only. Other name matches start `More Results`. A search narrowed to one type
by `type:` lists every match without folding. Name matches hold at most 100
channels (`LOCAL_CHANNEL_MATCH_LIMIT` in `soup/search/create-search-state.ts`),
the ones the best matches would rank first, so one letter in thousands of
channels lists one page; the search service's pages list the rest, and Search
folds the chats among them that the name search matched too. They match the query's words
only and follow `type:`; they are not listed while another operator narrows the
search (a status, a tag, a channel, a sender), which name matches cannot be
checked against. Featured documents, tasks, channels, chats and folders show
the same properties as the rows below them: local name matches carry none, so
`useFeaturedRows` (`next-soup/queries/featured-rows.ts`) reads the ones the
list shows as Soup rows by id, cache first (a folder by `projectIdSelf`, since
`folderId` names its subfolders). The chats folded behind `N more chats` are
read on their own once that row lists them, so the rows already read stay. Other list views (Home, Chat, Drive) still feature every name
match (at most 100 channels) under `Featured Results`, and read only their documents back.

Routines are found by name in a typed `Ctrl+K` **All** query, in touch Search's
**All** name results, and in the desktop Search page's `Best Matches`. They
come from the routines list (Quick Access `routine` bucket), not the search
service, and open the routine in the Agents workspace. They stay out of the
empty recency list and out of Home, Drive and Tasks searches.

On touch devices, the dock's **Search** button opens a persistent **Search…**
input in `/app/search`. It starts with Command Menu-style Quick Access name
search across every kind. With `enable-search-operators` off, the pill row
holds the categories **All, Email, Agents, Files, Tasks, Projects, Channels,
People** instead, names and full text are searched in the picked one, and the
field is plain text searched as typed. With it on, the field is the whole
search, as on desktop: it draws typed operators and reads them by the same
rules. Starters **From, Type,
Tag, Date, Unread** sit in a horizontal pill row at the top, below the
status-bar safe area; the query input stays in the bottom dock. A starter writes
its operator at the end of the field (`from:`, `type:`, `tag:`, `newer_than:`)
and lists its suggestions in place of the results; Date offers spans and a
picked date, and Unread toggles `is:unread`. A hardware keyboard on a phone or
tablet walks those rows, then Date's spans, from the field as on desktop: ArrowUp with none highlighted takes the last row and the caret stays,
ArrowUp on the first goes back to none, and Enter or Tab takes the highlighted
row (Mail's `moveSuggestionHighlight`); with none highlighted, Enter still runs
the search, as the keyboard's Search key does. Once the text sets an operator, its
pill shows the value (You, Tasks, a tag, Last 7 days) and tapping it again edits
it. Types the search joins as alternatives (`type:task OR type:meeting`) are
each named on the Type pill (Tasks or Calendar), and tapping it keeps them and
starts another `type:`, as the field keeps every type typed. The From and Tag
pills name every sender or tag the same way, joined as the search reads them
(You or ana@…; a and b without an `OR`), and tapping one that names several
keeps them and writes `OR from:` or `OR tag:` after them at the end, so the
next one is an alternative. Each starter row reads and updates its own Search history entry, including
while another entry is in front. Name results follow `type:` alone, listing
that type only as the Search view does (`type:doc` leaves out the folders,
databases and forms the Documents category lists, `searchIndexLeavesOut` in
`command/category-search-filters.ts`, and says Loading while only such rows
have loaded; `type:channel` adds DMs, the `dm` bucket the Channels category
leaves to DMs, `searchIndexAlsoLists`); any other operator, Mail's among them, lists full text, which sends operators beside a
word to the search service and lists operators alone through the feed. Typed
operators don't count toward the length that turns a search into a composer
draft. Commands and creation shortcuts are excluded. Empty queries show recent
entities.
A channel opened from a name or full-text result, a message match included,
keeps the result's channel name until the channel list loads
(`channelFallbackName`, as inbox rows pass it), so a slow cache shows the
channel's name, not **New Channel**.
Typed name searches also find known teammates and projects before their first
DM, with or without CRM. Existing one-to-one DMs replace person rows while
preserving name/email matches; selecting a person opens their DM, which the
first message creates when there isn't one yet. Verify it with a teammate who
has no conversation or CRM record.
Conversation search here, in Command K, and in the Chat sidebar matches participants
in any order, separated by spaces or commas, with name prefixes allowed. Naming
exactly its participants ranks a conversation after exact names, above a larger
group holding the same people. Ordinary DM entity matches also treat a first name
as exact; bounded personal-contact windows use their separate policy below.

Ordinary entity relevance keeps its fixed per-item score. Personal contacts use
exact normalized names, then every query word prefixing a name word in any order,
then literal contains, then address terms (`gmail.com`, or a local part unlike
the name). Each tier is recent-first with stable identity ties: `jo sm`
and `sm jo` can find John Smith; `jhn` cannot, while `ohn` can. Complete email
addresses and Macro IDs are exact identities, never display-name aliases.
Incomplete typed addresses use email-prefix matching.

Personal-contact suggestions now use bounded windows. Paging replaces the person
window and resets its virtual focus/scroll instead of retaining the directory.
CRM aliases resolve against personal contacts for only their current window;
late resolution must preserve the row's UI identity. Sender/speaker/creator facets
search local contact windows while open and retain selected labels independently.
Assignee facets keep their team/agent roster, the outsiders you assigned on
this device, and selected outsiders.
Verify off-page selection and Only on desktop and phone. A short/empty window
may still offer Next; it is not proof that the directory is exhausted.
Returning to a previously paged query or exclusion policy restarts at its first
window. An offline picker waiting for local context should recover when that
context arrives. Partial caches stay local even online; Refresh schedules background
sync rather than remote search. A tab with no usable local cache (unsupported
browser, or a cache taken over by a newer build) lists server contact pages while
online instead of showing options as unavailable. The server does not rank those
pages, so the first page of a typed search also reads the people the text names
and lists them first: the server's named people (with `enable-named-contact-search`,
the first 50 people in the whole directory whose name the text names exactly
or by word starts, ranked by the server as `contactsNamedBy`; without it, only the exact
name matches among the first 2,000 contacts), a whole typed address,
the viewer's teammates (the roster is looked up by ID, so a teammate is found
in a directory of any size), and anyone on the page itself, when a word of
their name starts with each typed word. They are ordered direct-message
partners (most recent first), then teammates, then everyone else, exact matches
before word-start ones; the server's looser matches follow in the same three
groups. Recipient and filter pickers have no direct-message facts there and
order by teammates only. Later pages are listed below in server order. If one
of the extra reads fails, or has not answered two seconds in when the page's
own rows have landed, the page lists without the people that read would have
added and still ranks the rows it has. Hydration/context changes restart stale windows and
must not revive earlier replies or clear authorization errors. Current-search DM metadata wins over an older stored
person target. Resolving 500 selected people keeps all 500 and looks up self
separately when that would otherwise overflow the batch.
On phones, name-result icons and avatars are scaled to 150% (16px artwork
becomes 24px), preserving row height and text alignment.
A name written as a channel, `#launch`, searches Channels for `launch` from All
or Channels, in mobile name search as in Cmd+K; `#` alone lists recent channels.

A search word holding `@` also finds a channel or DM by the address of another
active member, in every kind of channel, case-insensitively and in part
(`ana@example.com`, `ana@`, `@example.com`; quoted, the whole address); words
without `@` match names as before, and every word must match. A minus word
holding `@` leaves such channels out. Only channels the searcher is in match,
and their own address matches none. The server runs it in the channel name
search (`match_channel_names.sql`, one member probe per channel and address
word, under a 5 s statement timeout only then), which Search, the SDK's
`channels.search` and the agent's NameSearch use, with the query's phrase
quotes left out (`simple_channel::search_names`), so a quoted phrase matches
as its words; Search and the agent's NameSearch (`SearchChannelNames` over internal gRPC) drop
an `OR` between words, as no channel name needs it; `in:#` names match whole
channel names only (`member_address: None`, `outside_members: false`). The client
applies the same rule to its local rows with `memberAddressMatch`
(`core/util/member-address-match.ts`), through `createFreshSearch`'s
`getMemberAddresses`: Quick Access, Cmd+K and phone name search, the Search
view's and Chat sidebar's local matches (`createSearchState`'s `viewerId`), and
`in:#ana@`, which offers her channels and writes `in:#<name>`. In the Search
view and Cmd+K a named channel whose name holds none of the typed words shows
the address beside it (`search.matchedMember`, from `onlyMemberAddressMatch`,
through `shownMatchedMember` and drawn by `EntityTitle`; Cmd+K rows carry it as
`EntityItem.matchedMember`); a DM or a group named after its people doesn't.
`createSearchState` sets it on both lists it returns, `localFuzzyResults` and
`serviceSearchResults`, because the Search view builds its rows from those and
not from the merged `data`. Every wide channel row draws it in its own slot
after the 10rem name column, with or without a latest message, so the
addresses line up (`ChannelWideContent`); narrow rows keep it after the name. Phone
Search lists Cmd+K's items and shows it as Cmd+K does. Local rows
match a quoted address in part, as they match names loosely, and leave out a
channel by a minus address (`leavesOutRow`) on the Search view and in Cmd+K's
search draft. The search field (`SearchbarInput`) passes `keepsAsText`
to its mentions: `@ana` still opens the people menu, while a dot or a second
`@` (`@example.com`) turns it back into text that searches.

Every word, `@` or not, also finds a named channel through its outside members:
at most 20 active members other than the viewer who are not agents, not on the
viewer's team and not on the viewer's work domain (`channels_core::outside_members`).
A member's name, their address's local part and their domain match; a generic
domain (`gmail.com`) is left out and never the whole address. A word never starts
in the domain's last label, so `com` finds no customer channel while `acme`,
`acme.com` and a subdomain's `acme` do: the device writes `TOP_LEVEL_MARK`
(subsequence_match, mirrored in `string.ts`) before that label and its run
matchers start no word after it, and the SQL matches a word without a dot
against the domain minus its last label. The server sends
the list per viewer as `GraphqlSoupChannel.outsideMembers`, synced by the
channel lane's `SoupBackfillSyncChannelsWithMembers` (an older client's
`SoupBackfillSyncChannels` still runs instead: exactly one runs per pass), and
`match_channel_names.sql` applies the same rule, under a 5 s `statement_timeout`.
For a viewer in 500 or more channels a word first finds the people it names
through trigram indexes on `"User"` (an address's local part, its domain without
the last label, its whole domain) and on `macro_user_info` (the name), and only
their channels read outside members; a word without three letters or digits in
a row, or naming over 5,000 memberships, still reads them in every named
channel. A member without a `"User"` row (a deleted account, whose signup
support channel and memberships stay) then matches only by the channel's name.
When it fires, unified search leaves channel names out of that page (done)
rather than failing, and records `search.channel_names_outcome = timed_out` on
`perform_unified_search`; the channel-only gRPC search answers search busy, and
the agent's name search tool then answers without channels when it searched other
types too (a search for channels alone still fails, so an empty answer never
claims no channel has the name). The spans under it (`match_channel_names`, `search_channel_names`,
`search_names`) record `outcome = timed_out` rather than an error. The device indexes it in the
Quick Access projection (version 7, `outside_member_text` in cache_core), so
Cmd+K's and phone's cache search find the channel (each `quick_access.search_page`
span records `search.scanned_rows`, the rows the engine read, beside its
duration); the browser reads it with a
second by-key read (`GraphqlChannelOutsideMembers`), apart from the row's own
fields, because a record synced before the field lacks it.
`createFreshSearch`'s `getOutsideMembers` matches it in the in-memory matchers
(Quick Access, the Search view's local rows), after every name match. The
member a word found shows beside the name (`outsideMemberMatch`: the name when a
word found the name, else the address), on rows with the list and, for a
service row, from the pool's row or from its participants' addresses when no
row has the list.

For a nonempty query, **Search full text for “…”** appears above name results,
including when there are no matches. It retains the query and category and stays
in full-text mode while editing or switching categories. Clearing the query,
including whitespace-only input, returns to name search and retains the category.
Projects is always name-only: selecting it returns to name results and omits the
full-text action. People full-text search uses the existing channel-content scope.
Name mode makes no full-text requests; explicit full-text mode sends any query
that is not blank or only quote marks, a single character included. A term
under three characters matches as a whole word in document, chat, call and
email content (`pr` finds "PR", not "project"); names and channel messages
still match it as a prefix.

A channel or DM message also matches the words of the web links it shares,
whether its text shows the URL or a label: the names in the host
(`sketchpad` finds `app.sketchpad.example`), the domain (`sketchpad.example`) and
the words of the path, each word of a name joined by underscores included
(`system` finds `wiki/Solar_System`; a message indexed before December 2026
holds the joined name whole until its channel is reindexed). A message found only through a link shows that link as
its snippet, with the match highlighted. `http`, `https`, `www`, `com`, `org`,
`net` or the start of one, typed alone, find only messages whose text holds
them.

Contacts, agent sessions and commands list before the local cache answers a
typed query. While it has not, Command-K and phone name search show
**Searching…** under the listed rows, once the wait passes 300 ms. The line
fades in over 150 ms. A search that answers before it has faded in fades it
back out from there; once it has faded in, it stays at least 500 ms from when
it appeared. An answer that lands while the tab is hidden removes it at once.
If the cache engine restarts after a return to the tab, a search
refused during that restart is repeated as soon as the engine is back.

Email Quick Access searches cached thread subjects, sender display names, and
sender addresses, including the thread's earlier senders after someone else
replies. It returns one row per thread and never matches only a snippet or body.
Coverage is cached mail in the viewer's own inboxes (owned or delegated, the
inboxes Mail lists): automatic backfill includes 90 days of signal mail and 30
days of noise mail, plus other cached threads from those inboxes. A cached
thread from another member's inbox (the Shared backfill caches threads
shared with the viewer; opening a teammate's thread from a CRM record caches
it) shows, in results and recents, only while the cache holds it as shared with the
viewer, as Mail's Shared tab lists it; one never shared stays out. A revoked
share drops out once the cache learns of it: when the thread's record is
rewritten without the share, or when the Shared backfill's next full scan no
longer returns it and invalidates it; until then the thread keeps showing.
A typed query takes the cache's 500 best hits across every kind of result
before this filter, so a broad query can list fewer than 500 rows while more of
the viewer's threads match; those past the 500 were never listed.
When more than 499 hits come from other members' inboxes, the first 499 in
engine search order (the order the cache search returned them, before Quick
Access ranks names) are checked and the rest stay out. That check never holds
back the other rows: the viewer's own threads and other kinds of result list
first, and shared threads join in rank order when it answers; a shared thread
already on screen stays put while a cache change or a longer query checks it
again. Before the inbox list loads (a cold start or offline), the viewer's own
cached threads still show, from the inboxes the cache last held for them, once
that read answers; other kinds of result do not wait for it, and a teammate's
thread never shows. A device that
has never loaded the viewer's inboxes shows no cached thread until they load.
Use full-text search
for uncached older mail. No new backfill or server name-search fallback is added.
Email name results come from the normalized GraphQL cache; see the
[cache guide](../../apps/web/docs/graphql-normalized-cache-plan.md#cached-email-quick-access).

Category changes and **Search full text for** keep the same input mounted and
focused. The keyboard's key reads Search (`enterkeyhint="search"`): Return runs
the full-text search, as **Search full text for** does, and drops the keyboard to
show the results, as Mail's field does. With typed search
(`enable-search-operators`), an operator still being typed at the end (`after:`,
`from:`) gets a space first, so its suggestion rows give way to the results. Return is read from the line break it would insert, which an input
method's committing Return never inserts. While Universal Input's form shows,
the field is its editor: the key reads Return and inserts a newline, and the
Search bar expands with the text.
When **enable-universal-input** is on, 34 characters (regardless of word count) reveal
Universal Input's suggested form above the bar. The editor stays mounted while
classification and extraction update the form. Shorter edits keep the form until
the input is cleared. While the card is active, the normal search results and top
category tabs are hidden; clearing the input restores them. The card stays above
the keyboard with its type selector and action buttons visible; scroll the form
contents inside the card. Use the
explicit action button to create or send, or **Save as draft** to save an email.
Manual field edits keep precedence over later predictions. Event dates and times
are edited directly in the card; changing the start preserves the duration. The same PostHog flag
as Command K applies; when it is off, the view keeps normal
live search. Closing Search clears the input and its unsent suggested form.
For Search intent, extraction selects a search type before extracting only that
type's supported filters. Task status/priority/assignee/creator filters and channel
In/From filters use the same controls and resolution as desktop Command K.
The task Assignee facet reuses selected-first ordering when opening the picker,
with you, Unassigned, team members and the outsiders you assigned before
available agents, and the
**Search assignees...** placeholder.
Rows stay in place while selecting or deselecting. Existing selected outsiders
remain removable, but contact discovery is not available.
Created by, channel senders, and call speakers retain their existing people pools.
The shared global-search filters and results update live above the bar. Open a
filtered result directly; there is no separate Search submit action.
Opening a result hides search chrome while
preserving that Search history entry's query, category, mode, result order, and
scroll position. Opening a result does not promote it within that saved list,
even when its last-viewed time changes. Swiping back, pressing the native Back control, or using browser Back
returns to those results without focusing the input or reopening the keyboard.
Name-result ordering and scroll anchors identify a one-to-one DM by its other
participant, so a person keeps their place when their first message creates a
conversation with a new channel ID. Group conversations keep their own channel identity.
Native Search captures lightweight state when covered so deeper navigation can
unmount it. History saves the query/category/mode, an account-scoped item ID and
offset within that row, a fallback pixel offset, and at most 200 ordering IDs per
mode. It never stores result row objects or virtualizer measurement caches.
A remount reads current source data; it may show loading while those rows are
unavailable. Restoration waits for layout and fetches at most three additional
pages to find the anchor. Missing anchors, exhausted/no-progress pagination, or
the page limit use the available scroll range instead. Touch, pointer, or wheel
interaction cancels pending restoration so later pages cannot move the user.
Automatic viewport paging stays paused after recovery until the user interacts
or changes the query/category.
Matching current rows follow the bounded saved order; absent rows are not revived
from history. The live source owns result data and its cache lifetime. Leaving
Search through native dock navigation disposes its result view while lightweight
entries may remain reachable through history. Starting a new dock Search supplies
a fresh route session ID and computes a fresh order.
Snapshots are released when their history entry is removed/replaced or its pane
closes. Account changes recreate result sources/scrollers and cannot restore
another account's anchor or ordering. A failed or empty source cannot revive rows
from a historical snapshot. A later search
cannot overwrite an earlier entry. **Close search** ends the
session; opening Search from the dock starts in All/name mode. Opening it from a
tag (a mention, **Filter by**, the tags card) or the universal input's search
starts the session on that text instead, listing full text, with its tags and channels bound by id
as on desktop, and as a search even when its words would promote it to the
composer; editing a bound token lets go of it. Mobile search state
does not modify desktop search state. The dock search row has no Ask AI button.
If opening a person fails, search stays open with its query and category intact
so the result can be retried.

Verify sender-only `teo` matches with one- and two-character prefixes, then switch
categories with the keyboard up. In both name and full-text modes, scroll several
pages, open a result/snippet, and go Back: check the query, category, mode, visible
rows, and scroll position. Repeat Back/Forward and native swipe/Back; the keyboard
stays dismissed on return. Open Search from the dock and check All/name reset,
then revisit the earlier history entry and confirm its query is intact.
Open a result from midway through the list and confirm it keeps its original
position after Back, both when Search stays mounted and after deeper navigation
evicts it. Refresh row metadata and append pages; existing rows must keep their order.
Include a person without a DM: open them from midway through All/People results,
send them a message, then go Back and confirm that person's new DM is
still in the same place and opens the existing conversation on a second selection. Repeat with the DM arriving after
Search unmounts, and verify group DMs stay separate.
Switch accounts with a scrolled Search entry still mounted, then remount that
entry: neither path should retain the previous account's rows or scroll offset.
Repeat with a slow refresh: a remount waits for current rows rather than showing
saved row objects. Use an anchor on a later page and confirm restoration waits
for that page and responsive layout. Remove the anchor or keep it beyond three
additional pages and verify recovery stops at the available position. While
recovery is pending, scroll manually and confirm later pages do not move the
viewport. In full-text mode, repeat Back from a deep list and check the same row
returns to the same position when it is available within the recovery limit.
Inspect captured Search entry state: it contains bounded IDs and scalar state,
with no row objects, snippets, or virtualizer caches. Switch dock views repeatedly
and confirm old source rows can be collected even while lightweight history remains.
Clear with whitespace and check category
retention; select Projects from full-text mode and confirm it shows name results.
Repeat opening with a large recent list: results are virtualized, so transferring
keyboard focus should not mount every cached row. Scroll through later results
to the end to verify additional pages load automatically without a fixed Load more bar.
Search results start below the floating category row, with the same clearance on
phones and tablets. Check both name and full-text results with the keyboard open
and dismissed; categories stay at the top while the input stays above the keyboard. Same-query full-text refreshes keep the current rows visible
so paging does not collapse the list and reset its scroll position. Appending a
page preserves existing row elements, including when the service rematerializes
their data; scroll through multiple pages to check that the position stays put.

Search snippets carry their target in the destination pane's route search. Channel
messages open Chat at the message (replies open their parent thread); email snippets
open the matching message, Markdown snippets the matching node, PDFs the matching
page and highlighted text, agent snippets the matching turn/author, and call
snippets the matching transcript segment. Plain rows keep their existing behavior:
email rows open normally, while agent and call content results use their first hit.

Verify both a cold open and a result whose entity is already open in another pane,
including a Home or Drive detail: reuse keeps that pane's workspace and filters,
leaves the search pane intact, and scrolls to the target. Scroll away and click the
same snippet again to verify it re-targets. Repeat with Shift-click and Cmd/Ctrl-click
(new split and new browser tab), and check Back/Forward restores the earlier target.
Channel checks should include an older offscreen message, a reply, and then a root
message to ensure the previous thread target is cleared.
For a PDF that is still loading, clear its route target before pages become visible.
The old search hit must not apply afterward, and its normal initial position should
still restore if no target has been applied. A newer mention or preview target must
survive that cleanup and still open when the viewer is ready.

Agent-session results use the robot icon and show a highlighted transcript snippet.
`Show more [N]` expands additional matches, labeled **User / Agent · Turn N**.
N counts the matches the search returned, at most ten per result for a document,
chat, agent session or call, so `[10]` can mean ten or more.
Click a snippet to open `/app/agent/<uuid>` at that folded message; a plain row click
opens the first content match, or opens the session normally for a title-only hit. These are
ACP-backed sessions, distinct from legacy chat results. Legacy chat rename, delete,
copy, and move-to-folder actions are not offered on agent-session search rows.
