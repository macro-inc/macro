# UI conventions

## Home list loading

Home shows compact row skeletons during initial loading, with taller notification
placeholders on touch devices. Date grouping includes a placeholder heading.
Pagination appends three placeholders without replacing existing items; refresh
keeps loaded items visible. Wait for real rows before navigating or selecting.

## Top bars

On touch devices, check top bars with a nonzero safe area as well as at phone
and tablet widths. Collection headers clear the pane's full top content inset:
safe area only in composable CRM/Tasks/Drive, plus the floating split header in
Reviews. Floating entity split headers add the same 0.5rem top gutter as
collection controls, with that gutter included in the measured content inset.
Native project detail navigation also clears the safe area, with its
content directly below it. Content nested below an in-flow header must not add
the same inset again. See the [mobile layout rule](../../.agents/rules/web/mobile.md#layout-and-chrome).

Use one desktop header row: title or breadcrumbs, then view tabs, on the left;
semantic control islands on the right. Collection headers use `ListHeader`:
filters, view options, New, then expandable Search. Related detail actions share
a `HeaderActionGroup`; keep sharing, item navigation, and detail/view toggles in
separate groups. View tabs (channel, CRM record, and project sections, Signal and
Noise) are `Tabs`: separate pills at their bar's control height (`size="sm"`
in a detail header), never inside a group. A pane's top-bar view tabs take
`Tab`, `Shift+Tab` and `1`–`9` through `useViewTabHotkeys`, called beside the
`Tabs` with its element: the keys act only while those tabs are on screen and
the keyboard is on their pane (its list, the pane itself, or nothing focused
while the user last pressed or focused something in that pane), so a field,
an editor, a button, a detail beside the list or an open item without tabs
keeps normal focus order, at every width and with the sidebar collapsed.
Sidebar navigation (views, folders, scopes) is not tabs and takes no Tab or
number keys; tabs atop a list that is the sidebar (Chat's rail) are
that pane's top bar. A destination (`ViewSidebar.Item` in a `ViewSidebar.Nav`)
or a view on the app rail chosen with the mouse leaves the keyboard on the pane
even though the browser leaves focus on the button, so the next Tab switches
the tabs; a right click, or a control there that opens a menu, dialog or
picker or discloses a folder, chooses nothing, and a sidebar reached with the
keyboard stays focus order. Nothing else in a view binds `Tab`. Action groups use
`variant="secondary" finish="raised"`, fully rounded ends, and 8px gaps. Keep
the right side of a bar at one height: detail headers use `sm`/`icon-sm` segments
(28px controls); collection headers, beside New and Search, use `md`/`icon-md`
(32px). New and Search retain `md` sizing. Inside an `@container/split-header`
600px or narrower (the `@max-[600px]/split-header` rule header actions share),
New drops its label and keeps its icon, its caret when it opens a menu, its name
and its tooltip. A fully visible New or header action label has no
label-only hint (a header action shows its label as a tooltip only once the
header hides it); explicit contextual hints and shortcuts remain. Breadcrumb
names, channel activity lines and other truncating text show their tooltip
only when cut off (`TruncatedText`, or `measureTarget` on a control whose
text is measured; board card fields and gantt rows use `TruncatedCellText`,
a native title with no tooltip root per cell), and an empty property in the side panel has no hover card
repeating its empty state. The open Search field narrows, down
to its 96px minimum, before the header's actions would push its end and its
close button out of view; check a narrowed pane (Customers or Tasks at 760px,
or beside a docked sidebar) with the field open. A block whose split header is
32px passes `size="md"` to `SplitHeaderRight` so the header's own previous/next
island matches.
Compose their actions with `ButtonGroup.Button`; the group shares Button's frame
materials while each segment keeps its own interaction states. Standalone Buttons
remain independent. Nested shared actions reuse the containing group rather than adding
another frame, and a group with no visible actions renders nothing. Keep
tooltips on icon-only controls and collapse labels as a pane narrows (`Tabs
iconOnly`, then a menu). Decide those steps from whether the row fits with the
shared mechanisms, `createLabelCollapse` (`@core/signal/create-label-collapse`;
Reviews' list header, Email's list header, which hides its view options
and then its inbox tabs' labels before Search would leave the pane, Tasks' list
header, which hides its layout group and then its view options, Drive's list
header, which hides Sort and then Filter, CRM's list header, which hides its
view options, Visibility's label, Visibility, its filters and then its title
before New or Search would leave the pane, Calendar's
period controls, which show Today as its icon first, Email's phone reply buttons) or the split header's
`PriorityCollapse`, never a new measurement. Preserve specialized editor toolbars. A touch header
belongs to its view's mobile view, which lists every island it shows. A new one
shows Back, the title (tap it for the title menu), and Info, with other actions
in the title menu, as the email thread's does. A header split from a shared one
keeps what it had: a document's or task's also shows the access badge, the sync
indicator, and Ask Macro; a task's dispatch actions are under Code Actions in
its title menu at every touch width. A touch view that shows an item beside its list hosts that
same header in the pane, so it does not change between a split of its own and
a preview. Other touch headers keep
their current controls until their views are split. Recent, Folders, and Agents lists use the same islands (filters,
view options, New, expandable Search) with active filter chips below; Search
keeps its full-width field with facet chips under it. Inputs, search fields,
and filter chips are pills on the control frame. The [design system rule](../../.agents/rules/web/design-system.md)
lists which control to use for each role.

Desktop view-sidebar header actions use `size="icon-xs"` (24px) with 16px
glyphs for search, close, and collapse. Preserve each action's icon and the
shared Button touch targets; do not resize these controls through classes.
On touch devices, low-emphasis header actions remain borderless with their
existing hover and pressed states. Emphasized variants retain their treatment,
including an active call's green ink. Button size does not change variant colors
or framing. Primary, accent, secondary, danger, and success Buttons automatically use raised desktop styling and glass on touch. Use `finish="flat"` to opt out, or `finish="raised"` to frame a ghost/link action. Outline Buttons always stay flat, including when a finish is supplied.
Primary Buttons use solid monochrome emphasis (black in light themes, white in dark themes) for main actions such as create, save, submit, invite, and continue. Do not use accent merely because an action is primary. Accent Buttons use the theme accent and its resolved contrast color; accent emphasis is always explicit. Omitted variants use primary, and secondary remains the softer neutral action. Current Button usages trial secondary instead of outline; the outline API and canonical gallery examples remain available.
Button API and composition details live in the
[shared primitive contract](../../.agents/rules/web/ui-primitives.md#button-and-buttongroup).
Inline calendar-invitation text actions remove the transparent border to keep alignment.

## More menus

Top-level action rows use one appropriate shared interface icon, including Mute
and Change icon. Match each action across header, context, preview, and mobile
menus using the [canonical action icons](../../apps/web/src/components/icon/system/README.md#menu-action-icons);
simple choices such as mute durations stay text-only. Copy items in menus
(dropdowns, context menus, overflow menus, and mobile action sheets) copy and
close the menu like any other action, with no check and no toast; a failed
copy reports the error. A copy button that stays on screen (share dialogs, the
header Copy Share Link button, message hover toolbars, settings, popovers)
keeps its label and turns its icon into a plain green check after the
clipboard write succeeds. A keyboard shortcut or command-menu copy, which has
no control left to show anything, confirms with a `Link copied to clipboard`
toast. On desktop, the header Copy Share Link tooltip explains that sending
the link in a Macro message updates recipients' access. Ordinary actions close
immediately without waiting; desktop Change icon and Add tag open the existing
pickers inside submenus instead.

## Entity icons and colors

Ordinary Markdown, snippets, routines, task projects, forms, and databases support
shared entity appearance. Users with edit access click the header icon or choose
**Change icon** after Rename in an entity menu, with its appearance icon.
Editable document and task-project header icons open the picker separately from
their breadcrumb name's navigation button. Read-only and flag-disabled icons stay
inside that navigation button. Header buttons are 24px with unchanged 16px glyphs
and the shared larger touch targets. Row icons still navigate. Sidebar category icons do
not change. Drive folders, tasks, skills, and internal descriptions do not have
appearance editing.
Document content titles have no leading icon or Add icon pill; use the header
icon or More menu to edit appearance.
Editing requires `enable-entity-appearance`; disabled or loading flags hide all
entry points, and disabling closes an open picker. Saved appearance remains
visible, including public/read-only views; API/SDK access and permissions do not
change. Locally, set it in the stack's flagPig dashboard.

Desktop header icons use a compact 344px anchored popover; desktop menu entries
use the same picker inside a submenu, with a matching skeleton while its code
loads instead of the branded logo loader. Phones retain a bottom sheet with
**Remove**, Icons/Emoji tabs, and **Done**. Picks save immediately and the picker
stays open. Escape, outside clicks, and Done close without undoing saved choices.
There is no draft, preview header, or Apply/Cancel footer. Failed saves roll back
the rejected choice without replacing a newer edit.

The Icons tab shows Default (a ring in the entity's type color) and the same
twelve fixed colors as tags, in tag-palette order. Swatches wrap in narrow panes.
The Emoji tab hides the row; emoji retain native colors. **Remove** clears only
the icon, while Default clears only color.
Recent picks are stored per account and include only current picker choices.
The dedicated entity catalog has fourteen sections; tooltips show icon nouns.
Search matches names and nouns (for example, Idea and Dining), plus emoji.
Retired icons and aliases remain renderable without appearing in the picker.
Both catalogs render virtualized rows,
including search results. Arrow keys traverse all rows, not only mounted cells;
Enter picks, and typing focuses search. Recent reordering preserves focus. The
Emoji category bar stays pinned and jumps to unmounted sections. Both tabs show
the compact “Everyone with access sees this icon” footer.
Opening the editor must not blank or remount the surrounding app.

Readers, including public viewers, see saved appearance wherever an entity icon
already appears. Appearance edits do not reorder content, update content recency,
or send notifications. They create entity-history entries without entering
broader activity feeds. Copies and template instances retain the appearance,
except that an agent creating or changing a routine may pick its look; it never
replaces a look the owner chose.

## Responsive workspace navigation

At the narrow breakpoint, docked ViewShell navigation closes over 140ms while
Main expands to its narrow layout. The sidebar remains inert through the closing
animation, then unmounts. Show navigation opens the dismissible overlay instead;
required navigation opens that overlay immediately. Returning to wide restores
the saved docked state without changing the sidebar preference. Reduced-motion
settings and missing animation support skip the closing animation. A view whose
aside is its entity list passes `asideList` instead: narrow, the list fills the
shell until `open`, then Main does, with a Back button (calling `onBack`) in
place of Show navigation. Chat and Notifications use it.

## Canonical desktop surfaces

Use `not-touch:elevated` for existing desktop control surfaces other than Button
and ButtonGroup. Button applies its raised desktop recipe and the shared touch
glass utility automatically; ButtonGroup applies the same material once to its
frame. Explicit segments remain flat. Inputs and unselected tab pills retain
their existing surfaces.
In dark mode, compact controls use thinner, lower-opacity edges than composers
and floating panels. Keep desktop shadows close and faint, with only a slight top
highlight, and define the border with subtle edge contrast.
Inside composers, dialogs, and menus, controls use `control-raised`: a lighter
fill in dark mode and a faint neutral tint in light mode. Keep the container's
base fill and border treatment; nested controls separate by fill rather than
stronger outlines or shadows.
In light mode a fine outline vanishes against near-white content, so controls
draw a full 1px frame edge, menus keep the glass cast shadow, and
`ComposerSurface` (composers and settings cards) keeps the wide `composer-shadow`
halo. Touch surfaces retain their existing shadows.

Kanban boards advance one relative `Layer`: lanes use `bg-inset` and cards use
`bg-surface`. Light themes add a subtle `border-edge-frame` and medium shadow;
dark themes keep transparent card borders and the small resting shadow. Drag
previews retain the source's resolved background and surface tokens so cards and
whole lanes keep their appearance outside the board's layer context.

Desktop view tabs share one flat rounded track, with a small inset and a fully
rounded selected pill. Use borders and selected fills without raised edges,
gradients, or shadows. Buttons use variant-specific pressed fills. Wrapping
preset choices can remain separate pills. Keep each surface's existing touch
treatment and the agent composer's sliding track (`variant="track"`).

Mobile chrome marks selection in ink, never the accent: the selected pill tab
fills with ink, the current dock icon and drawer row stay at full ink while
their siblings dim, and a checked filter option gets an ink check. The accent
stays for attention — unread dots and filter counts.

Reuse `Button`, `Input`, `InputGroup`, `Tabs`, `ComposerSurface`, `menu-surface`, and
`elevated-surface` instead of introducing one-off surface styling. Every menu,
popover, floating toolbar, and editor panel (including the Figma, PowerPoint,
and Photoshop editors) floats on `menu-surface`; dialogs open through `Dialog`.
Loading states use the shared Skeleton, with content aligned to the loaded
view. List view skeletons show the same one-row header, with tabs and controls
as placeholders.
Settings
cards inherit `ComposerSurface` through `SettingsSurface`. Use the shared surface; do not
add diagonal reflections, dark inset shading, or custom shadows.
Touch retains its existing glass treatment.
The agent composer's tray sits below that surface with its own fill, and holds
the Chat/Code switch; the open tray gives the input its multiline layout.

## Scrolling content

On wide touch layouts, floating composers and page actions stay within the
preview or detail pane that owns them. Their width follows sidebar collapse and
resizing, while app navigation retains its global placement.

Desktop Email, Drive, and Tasks lists, email threads, and the Channels thread feed
and navigation lists use a linear 32px top fade as content scrolls
beneath the header. The fade grows with the scroll
offset and clears at the top; it does not blur content or change mobile fades.

On touch, glass surfaces draw an even 1px hairline edge with no highlight or
bevel (see [mobile glass feedback](navigation.md#mobile-glass-feedback)).

## Selection controls

Unchecked checkboxes and radios have transparent faces. Selected controls use the
accent fill and a contrasting mark; a partially selected checkbox uses a dash.
Checkbox marks animate on both selection and deselection. Switches have an accent
on-state and a larger rounded thumb that widens only while pressed. Reduced-motion
preferences suppress these transitions.

Use the root size prop rather than overriding the box or its glyph. Checkbox and
radio defaults stay 16px; compact list controls stay 14px. Switch toolbar and
settings sizes retain their existing geometry. Native keyboard behavior, form
values, labels, disabled/read-only state, and surrounding row hit targets stay
unchanged. See the [selection-control API contract](../../.agents/rules/web/ui-primitives.md#selection-controls).

## List selection toolbar

A list's selection shows the shared selection toolbar
(`EntitySelectionToolbarModal`) in its split: the count, Actions, and Clear
with its close button. When Clear, the close button, or Escape pressed on one
of them takes the toolbar away, focus returns to the list at its highlighted
row, so the list's keys and Tab carry on from there. A selection cleared while
focus is elsewhere (the Actions menu, a button beside the list) leaves focus
where it is. Every list that shows the toolbar passes its list element as
`list`.

## Recipient suggestions

New message/channel, main email, call, routine-template and sharing pickers search personal
contacts through one bounded list. Type to find later contacts; scrolling to the
end lists the next page below the earlier ones, up to 500 rows, and PageDown or
ArrowDown at the end does the same from the keyboard. A page with no matching
rows reads on until one matches or the directory ends; only a failed page shows a
**Retry options** button. Closing and reopening starts at the first page, without
clearing selected/custom chips.
Explicit participant/agent/thread choices remain scoped extras. Matching addresses
are deduplicated while keeping the caller's selected representation. Picking a
selected row again removes it, except where the picker sets
`markAlreadyAdded` (the email composers): there it is dimmed with its check and
can't be picked; its chip's X or Backspace removes it. The composers also pass
the other fields' recipients as `addedElsewhere`, so a person already in To, Cc
or Bcc is dimmed the same way in every field, matched by address, and their
address typed again is cleared instead of added. Other recipient surfaces
are migrating separately; these controls do not change the AI planner's people pool.

## Property people pickers

Personal user rows and calendar guest pickers list each further page below the
earlier ones as the list scrolls (PageDown on desktop). Selections and scoped extras stay independent of the page; names
from a chosen row survive later searches. A returned person page is not capped a
second time, and broader native/server matches are kept. Search changes immediately
remove stale person results from keyboard selection while the source debounces its
read. Explicit team/participant pools remain scoped rather than becoming directory
search. Custom calendar addresses are added only by choosing their Add row; a
complete address never resolves through another person's display-name alias.

## Multiselect dropdowns

Use `Dropdown.MultiSelectItem` for filter options, not independent settings.
Clicking an option's row or its checkbox toggles only that option and keeps
the menu open. Shift-click or **Only**
replaces that group's selection with the option and keeps the menu open, even
when it is already the sole selection. Other filter groups stay unchanged.
Only also clears persisted selections missing from the current options. Dynamic
`ListFilterDropdown` callers supply `selectedIds` so hidden values remain known;
ordinary checkbox and row actions preserve those values.
Callers with deferred persistence supply `onGroupSelectionChange` to replace a
whole group's selection in one write, without intermediate per-option writes.

Arrow keys navigate. Space toggles a focused menu row; Enter adds and closes;
Shift+Enter selects only that option without closing. Searchable filters retain
input focus and use Enter/Shift+Enter on the highlighted search result.
A searchable group's `createOption` turns typed text no option lists into a
leading `Add “…”` row, so a typed address joins the selection like an option.
**Only** sits at the right on hover or keyboard highlight and remains visible on
touch devices. Touch rows and checkbox hit areas use the shared touch sizing.
Existing mobile filter drawers retain their toggle-and-stay-open behavior.
Inbox selectors retain their explicit **Only**/**All** reset action.

Query-driven filter groups keep the existing menu/drawer controls but load only
while open. Their source keeps all selected IDs in the collection (including
unavailable values), separately from the current visible window. Do not apply a
second substring filter to already matched source rows. Scrolling to the end
lists the next page below; scroll and virtual focus reset only for a new search,
not when a page is added or selection labels or highlights change. Checkbox
toggles and added pages keep row order stable. A zero-result page reads on by
itself; only a failed page offers Retry options.
`ListFilterGroup.createSource` requires explicit `selectedIds` and multiselect;
static groups keep their existing behavior.

| Pointer dropdown | Touch dropdown |
| --- | --- |
| ![Only appears on the highlighted row](assets/multiselect-dropdown-desktop.png) | ![Only stays visible on touch rows](assets/multiselect-dropdown-touch.png) |

## Mobile filters

Adjacent checked options in a filter section share one continuous selection
surface, rounded only at the top and bottom of each run. Unchecking a middle
option splits the surface into separate rounded groups; isolated selections and
single-select rows keep their rounded shape.

## Dialog actions

Cancel uses a ghost button. Use primary for the main confirm, save, or create
action; it uses the theme accent. Use neutral for solid monochrome emphasis and
secondary for softer neutral actions. Loading actions use `loading`. Mobile
confirmation drawers use the same action hierarchy.

## Property collections

Use a 4px vertical gap between all property rows, including inline Tags and
transitions between regular fields and collection fields.
Separate populated property lists from the bottom Add property action by 16px,
using list bottom spacing rather than an action margin so empty lists leave no gap.
Keep property names on one line. Let collection headers use available space up
to their actions before truncating; value rows retain the shared label column.

Empty multi-entity collections show only their property header, without a
placeholder or reserved content area. Align their labeled ghost Add button with
the shared value-selector column, allowing longer names to borrow available
space. Populated collections use an icon-only ghost
Add button at the right, immediately before the pin action. Keep Add actions
extra-muted until hovered or keyboard-focused.
While dragging a compatible app item, tint the property name and show a small
tray-arrow drop icon without expanding the row. Hovering a populated property highlights
its existing item list as the dashed dropzone, without a separate box or layout
shift. Empty properties reveal a full-width dashed dropzone below the field label.
Use 300ms transitions with reduced-motion support; this first pass does not use
pointer proximity. Hide collection Add buttons during app-item drags while
preserving their layout space. Incompatible or unavailable collections retain
their height and show no rejection feedback. Dropping adds a reference without
moving the original item.
Existing references stay in place. Duplicate references, the owning entity's
matching type-and-ID pair, unsupported item types, and types outside the property's
restriction are ignored. Read-only, metadata, loading, saving, and open-editor
states reject drops. Picker saves, drops, chip removal, and row removal share a
busy state through save and refresh, preventing stale references from replacing
newly selected values.
New references appear immediately in the collection as pending chips with an
inline spinner through saving and refresh. Use the dragged item's label while
its preview metadata loads. Failed saves clear pending chips through the existing
error flow. Pending chips cannot be opened or removed. Click a saved chip's
name to open its item (a contact, company, task, document, channel, email,
folder or project); shift-click opens it in a new split, and an item already
open in another split is brought forward instead of opened twice. The Add
button opens the picker and a chip's remove control removes that value; a chip
never opens the picker. People who can't edit the item still open its values. A persistently
mounted status region announces additions, including picker saves. Removed
references disappear immediately and are restored from the last confirmed values
if saving fails. A failed refresh does not undo a successful save: keep confirmed
edits visible until the query reflects them, and base subsequent edits on those
values. Other values remain visible; further edits and drops stay locked during
that operation. Add and value edits also remain disabled while the initial
collection loads.

The empty dedicated Tags section uses a compact, tag-icon Add tags outline button,
without a separate message, card, title, or description. Keep the button
permission-gated and connected to the existing tag picker; read-only sections
show “No tags added yet” instead.
Inline Tags property rows remain compact.

The **Add** action remains the keyboard/touch alternative. This target does not
upload files dragged from the computer. A persisted drop changes property data;
use only disposable items and properties when that mutation is authorized.

## List-item sharing

Right-click a shareable list row and choose **Share**. The sharing dialog must
remain open after the context menu closes, with recipient selection and the
optional message available. Dismiss it with Cancel, then reopen Share on the
same row and confirm focus enters the recipient selector again. Opening or
cancelling the dialog does not change access; do not submit shares on real dev
data unless authorized.

## User cards

Avatar and user-mention cards open on hover on pointer devices and as a bottom
sheet on touch devices. With a keyboard on a touch device, Tab to the trigger and
press Enter or Space; verify focus enters the sheet and returns to the opener
after dismissal or copying, including after reopening. DM, Open contact, Assign
task, and Settings should leave focus in their destination when the sheet closes.
On pointer devices, avatars should stay out of the Tab order while still opening
their cards on hover. Copy email/name confirms only after the clipboard
write succeeds: the hover card shows a checkmark, while the sheet closes. A failed
write shows failure feedback and leaves the card open for retry.

## Floating block information panels

Actions live in the top bar immediately before Share, with consistent compact
buttons (labels collapse on narrow headers). There are no Actions sections in
information panels. Markdown/tasks include Ask Macro and document/task dispatch; email
includes Ask Macro and Create task; PDF, calls, and pull requests include Ask Macro. Native
projects put Delete in the `Project actions` menu after the project title.

Standard metadata appears at the top of each panel, before the interactive
sections and separated by a muted divider. Each row places its label without an
icon in a left column sized by `--sidepanel-label-width`, followed by a nearby
left-aligned value. Metadata, property grids, and inline Tags share this column
and 12px label-to-value gap; metadata rows retain their 8px vertical gaps.
Word and character counts appear last. There is no standard Details or Stats
disclosure. Agent runtime information remains in its dedicated Session section.
Section headers and bodies use 12px horizontal insets, with 12px bottom padding
on the body. Collapsible headers place the shared view-sidebar caret immediately
after the section name, with matching hover and focus treatment rather than an
underline. Editable Properties and Tags headers have a right-aligned, icon-only
Add action, visible whenever the section is expanded, that opens the existing
picker. Compose actions natively with the section and their owning state;
do not mount them through a portal. Keep read-only sections free of Add actions.

Block information panels float over the right side of the block without changing
the content width or its centered position. A single rounded bubble fits its
contents, with `edge-muted` dividers between sections. Its height is capped at
the block height with internal scrolling. At every width it starts closed and
acts as a split-local overlay menu on desktop. The top-right sidebar icon, rotated
180 degrees, opens it, and clicking outside dismisses it. On touch devices the
control uses the Macro info-circle icon and opens the standard bottom drawer
with a drag handle, scrollable sections, and safe-area/keyboard-aware spacing.
Dismiss the drawer by swiping down or tapping its backdrop. Opening is never
restored from saved preferences or triggered by the global chrome shortcut. The 320px bubble enters
with a slight slide from the right and a 120ms fade;
closing fades it out in 70ms.
This applies across Markdown/tasks,
snippets, email, calls, agents, pull requests, projects, and all file blocks
including PDFs, images, code, video, canvas, and unknown file types.
CRM company and contact views (inside the CRM workspace and in standalone
blocks) are the exception: a pane at least 900px wide opens the bubble beside
the record and pads the overview, and clicks on the record do not dismiss it.
Narrower CRM panes keep the closed overlay described above. See the
[CRM guide](crm.md).

## Interface icon review

Interface glyphs use the original Macro SVG family. Open `/app/debug/icon-gallery`
to review regular, filled, and bold variants at 14/16/20/24 px in light and dark
themes. The Original icons tab is the default; Legacy animated icons remains
available. Interface icons never animate on press or hover. Control layouts and
hit targets are independent of glyph geometry. See the [icon guide](../../apps/web/src/components/icon/system/README.md).

![Original icons in the live gallery](images/icon-system.png)

![Joined desktop view tabs](images/joined-view-tabs.png)

On desktop, multiple splits have a small close button nested into each frame’s top-left corner, outside the topbar. A lone split has no close button; touch layouts keep header controls.
