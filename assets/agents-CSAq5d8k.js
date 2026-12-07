import{O as e,V as t,et as n,g as r}from"./cream-preview-DX971XbI.js";var i=e(`<kbd>g`),a=e(`<kbd>a`);function o(e){let n={a:`a`,blockquote:`blockquote`,code:`code`,h3:`h3`,li:`li`,p:`p`,pre:`pre`,strong:`strong`,ul:`ul`,...e.components},{Note:o}=n;return o||c(`Note`,!0),[t(n.p,{children:`Macro agents live and work inside your workspace, so one prompt can reach your email, tasks, docs, calls, channels, and connected tools. They can search and read anything you can see, draft emails and documents, create and update tasks, post in channels, and run on a schedule. Everything they do is attributed to you and bounded by your permissions.`}),`
`,t(n.h3,{id:`guide-the-agents-workspace`,children:`The Agents workspace`}),`
`,t(n.p,{children:`Agents lists every conversation you've had, named automatically from your first message, and you can pick any of them back up where you left off. Ask for summaries, clarifications, drafts, or a status check. Agents answer using everything in your workspace, not just the current thread.`}),`
`,t(n.blockquote,{get children(){return[`
`,t(n.p,{get children(){return[`Use shortcut `,r(i),` + `,r(a),` to go to Agents.`]}}),`
`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Chat`}),` and `,t(n.strong,{children:`Code`}),` are the two kinds of conversation.`]}}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{get children(){return[t(n.strong,{children:`Chat`}),` works in your workspace: documents, email, tasks, channels, and the rest of what you can see.`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Code`}),` works on a repository. The session shows the repository, branch, and linked pull request. See `,t(n.a,{href:`/github#guide`,children:`GitHub integration`}),`.`]}}),`
`]}}),`
`,t(n.p,{get children(){return[`The composer starts in `,t(n.strong,{children:`Auto`}),`, which sends each prompt to your usual chat agent, or to your usual coding agent when the work is code. Choose `,t(n.strong,{children:`Chat`}),` or `,t(n.strong,{children:`Code`}),` to start that kind every time.`]}}),`
`,t(n.p,{get children(){return[`Group conversations by `,t(n.strong,{children:`Type`}),` and the sidebar splits into `,t(n.strong,{children:`Chat`}),` and `,t(n.strong,{children:`Code`}),`. Filter by `,t(n.strong,{children:`Type`}),` to show one of them.`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`New conversation`}),` starts a conversation. The `,t(n.strong,{children:`Agent`}),` selector in the composer sets the agent or model. `,t(n.strong,{children:`Search conversations`}),` filters by title. Right-click a conversation to rename, favorite, share, or delete it.`]}}),`
`,t(n.p,{get children(){return[`A notification appears on `,t(n.a,{href:`/docs/product/home`,children:`Home`}),` when an agent finishes or needs an answer.`]}}),`
`,t(n.h3,{id:`guide-full-workspace-context`,children:`Full workspace context`}),`
`,t(n.p,{children:`Agents answer from your email, messages, tasks, docs, calls, and connected tools, not just your chat history. That's why you can ask a broad question ("what's the latest on the Acme deal?") without pointing them at anything.`}),`
`,t(n.p,{get children(){return[`When you want to be exact, @mention a specific channel, doc, task, or thread right in your prompt. That pins the context and skips the search, so agents work from precisely the item you mean. See `,t(n.a,{href:`/docs/concepts/mentions#mentions-in-agents`,children:`Mentions in Agents`}),`.`]}}),`
`,t(o,{get children(){return t(n.p,{children:`Agents inherit your permissions: they can only see what you can see, and anything they create or send is attributed to you. Start prompts with "draft, don't send" until you're comfortable letting them act.`})}}),`
`,t(n.h3,{id:`guide-what-agents-can-do`,children:`What agents can do`}),`
`,t(n.p,{children:`Agents have a broad tool set and will reach for the right tools on their own. In one conversation they can:`}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{get children(){return[t(n.strong,{children:`Search & read`}),` — find and read across docs, threads, chats, and records`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Write docs`}),` — create, edit, and rename documents`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Tasks & CRM`}),` — create tasks and set status, priority, assignees, and other properties on tasks and company records`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Email`}),` — draft a reply in an editable composer for you to review and send`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Channels`}),` — read a channel or thread and post messages back into it`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Calls`}),` — read call recordings and transcripts and turn them into tasks or summaries`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Web`}),` — search the web and fetch pages when the answer isn't in your workspace`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Import`}),` — pull content in from Notion, Linear, and Slack when you migrate`]}}),`
`]}}),`
`,t(n.h3,{id:`guide-agents-in-channels`,children:`Agents in channels`}),`
`,t(n.p,{get children(){return[`Mention `,t(n.strong,{children:`@Macro`}),` in any `,t(n.a,{href:`/channels#guide`,children:`channel`}),` to pull agents into the conversation with the whole channel as context. They show up in the normal @-mention typeahead, read the thread, and reply inline. Agents can also post their results back into a channel or a specific thread as part of a longer task.`]}}),`
`,t(o,{get children(){return t(n.p,{get children(){return[t(n.strong,{children:`@Macro`}),` invokes the built-in agents. They're separate from `,t(n.strong,{children:`custom bots`}),` — named integrations you create with their own API tokens and webhooks to post into channels programmatically.`]}})}}),`
`,t(n.h3,{id:`guide-routines`,children:`Routines`}),`
`,t(n.p,{get children(){return[`A `,t(n.a,{href:`/routines#guide`,children:`routine`}),` is a saved prompt that runs on a schedule or when activity happens in Macro, such as a new email or a task status change.`]}}),`
`,t(n.h3,{id:`guide-skills`,children:`Skills`}),`
`,t(n.p,{get children(){return[`A `,t(n.a,{href:`/skills#guide`,children:`skill`}),` is a saved set of instructions an agent follows. Type `,t(n.code,{children:`/`}),` in an agent composer to attach one.`]}}),`
`,t(n.h3,{id:`guide-custom-agents`,children:`Custom agents`}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Settings → Agents`}),` creates agents with a name, instructions, default model, and the machine it runs on: Macro's own, a hosted coding agent, or your own computer. See `,t(n.a,{href:`/docs/AI/bring-your-own`,children:`BYO agent`}),` to connect Claude Code, Codex, or another local agent. See `,t(n.a,{href:`/docs/AI/cursor`,children:`Cursor`}),` to run coding agents on your Cursor plan.`]}}),`
`,t(n.h3,{id:`guide-choosing-a-model`,children:`Choosing a model`}),`
`,t(n.p,{children:`A model picker sits in the composer. You can choose a model per conversation depending on how difficult you deem the question. Your choice is remembered for that conversation and carried forward when you start a new one.`}),`
`,t(n.p,{children:`On the Free plan, the model is Gemini 4 Hydrogen. Pro, Business and Max include Anthropic's Sonnet 5.5, Opus 5.5, and Haiku 5.5, OpenAI's GPT-6 Astra, GPT-6.2 Sol, and GPT-6 Luna, and open-weight models.`}),`
`,t(n.p,{get children(){return[`Agent chats count as AI usage. Each plan includes a monthly amount, and some models use more of it than others. `,t(n.strong,{children:`Settings → Usage`}),` shows how much of that amount you have used. See `,t(n.a,{href:`/pricing`,children:`Pricing`}),`.`]}}),`
`,t(n.h3,{id:`guide-mcp-setup`,children:`MCP setup`}),`
`,t(n.p,{get children(){return[`Macro's MCP server lets AI clients like Claude Code, Codex, and Cursor work with your workspace directly. Connect once by going to `,t(n.strong,{children:`Settings → MCP server`}),` (authorize with your Macro account — MCP access is included on every plan, Free included), or point a client at the endpoint below.`]}}),`
`,t(n.pre,{get children(){return t(n.code,{className:`language-text`,children:`https://mcp-server.macro.com/mcp
`})}}),`
`,t(n.p,{get children(){return[`See `,t(n.a,{href:`/docs/AI/mcp/overview`,children:`Add Macro MCP`}),` for client-by-client instructions.`]}}),`
`,t(n.h3,{id:`guide-mentioning`,children:`@mentioning`}),`
`,t(n.p,{children:`Agent conversations are entities like everything else in Macro, so you can @mention a conversation from a doc, task, email, or channel to link back to a conversation. And it works the other way too: @mention docs, tasks, channels, people, and more inside a prompt to hand agents exactly the context you want.`})]}function s(e={}){let{wrapper:r}=e.components||{};return r?t(r,n(e,{get children(){return t(o,e)}})):o(e)}function c(e,t){throw Error(`Expected `+(t?`component`:`object`)+" `"+e+"` to be defined: you likely forgot to import, pass, or provide it.")}export{s as default};