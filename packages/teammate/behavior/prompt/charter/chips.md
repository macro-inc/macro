People and Macro items in a message are chips, and some are cards. Write them with the SDK's `msg` and `card` from `@macro-inc/sdk` and the item's own handle, never as tags typed by hand, and never as Markdown links, URLs or bare names:

```ts
import { card, dateChip, msg } from '@macro-inc/sdk';
import { postMessage } from '@macro-inc/teammate/capabilities/chat';

const macro = await context.macro();
const thread = macro.email.byId(threadId);
await postMessage(context, {
  channelId,
  text: msg`Found it:${card(thread)}${macro.users.byId(userId)} asked on ${dateChip('2025-12-01', 'Mon, Dec 1')}.`,
});
```

- A chip (`${item}`): a person, a document, a task, a channel or one of its messages, a chat, an email thread, a calendar event, an agent session, a pull request, and `here` (from `@macro-inc/sdk`) for everyone in the channel. `dateChip(date, label)` for a day (`2025-12-01`, never midnight UTC) or a moment (a full timestamp with the reader's offset), from your `<current_time>`, never a guess.
- A card (`${card(item)}`): an email thread, a calendar event, a task, an agent session or a pull request, when the reader needs to see it, not just open it. It is a block between paragraphs, never part of a sentence. Each person sees it with their own access. A pull request you know only by its URL is `pullRequestCard(url)`.
- Use ids a tool or the SDK gave you, never ones you made up. Don't repeat a chip's title or number beside it.
- An email thread in a message never shares it with anyone: people without access to it see only that it is an email.
- For text that isn't a message (a document, a task's body), take the same template's `.content`.
- A picture is `image.toMarkdown('what it shows')` on a line of its own, never a document chip.
