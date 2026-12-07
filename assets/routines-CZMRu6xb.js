import{O as e,V as t,et as n,g as r}from"./cream-preview-DX971XbI.js";var i=e(`<kbd>cmd`),a=e(`<kbd>f`);function o(e){let n={a:`a`,code:`code`,h2:`h2`,h3:`h3`,li:`li`,ol:`ol`,p:`p`,strong:`strong`,ul:`ul`,...e.components};return[t(n.p,{get children(){return[`A routine is a saved prompt that an `,t(n.a,{href:`/agents#guide`,children:`agent`}),` runs on a schedule or in response to workspace activity.`]}}),`
`,t(n.h2,{id:`guide-creating-a-routine`,children:`Creating a routine`}),`
`,t(n.ol,{get children(){return[`
`,t(n.li,{get children(){return[`Open `,t(n.strong,{children:`Routines`}),` in the Agents sidebar and click `,t(n.strong,{children:`Create Routine`}),`.`]}}),`
`,t(n.li,{children:`Enter a name and instructions. Instructions support @mentions.`}),`
`,t(n.li,{children:`Select the model or agent from the first chip below the prompt.`}),`
`,t(n.li,{get children(){return[`Click `,t(n.strong,{children:`Add trigger`}),`. A routine runs when any of its triggers fires.`]}}),`
`,t(n.li,{get children(){return[`Click `,t(n.strong,{children:`Create routine`}),`. `,t(n.strong,{children:`Start enabled`}),` is on by default.`]}}),`
`]}}),`
`,t(n.h2,{id:`guide-triggers`,children:`Triggers`}),`
`,t(n.p,{get children(){return[`A trigger is when the routine runs. The saved prompt does nothing until one fires, which is how the agent keeps working after you close the conversation. A routine can have more than one, and it runs when any of them fires. Click a trigger chip to edit it. Choose `,t(n.strong,{children:`Remove trigger`}),` to delete it.`]}}),`
`,t(n.h3,{id:`guide-email`,children:`Email`}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`New email received`}),` runs when mail arrives in any of your `,t(n.a,{href:`/email#guide-multi-account-inbox`,children:`email accounts`}),`, including one someone shared with you. Use it for work that starts in email, such as filing a receipt, drafting a reply, or turning a request into a task, while the message is still new. Spam, trash, drafts, and mail imported from the past do not start it.`]}}),`
`,t(n.p,{get children(){return[`To watch only some inboxes, click `,t(n.strong,{children:`+ Filter`}),` under the trigger, choose `,t(n.strong,{children:`Inbox`}),`, and check the inboxes. With none checked, it watches all of them.`]}}),`
`,t(n.h3,{id:`guide-channels`,children:`Channels`}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{get children(){return[t(n.strong,{children:`Channel created`}),` — a channel you can access is created`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Message sent in channel`}),` — someone sends a message in a channel you choose`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`@ mentioned in channel`}),` — you are @mentioned in a channel you choose`]}}),`
`]}}),`
`,t(n.h3,{id:`guide-documents`,children:`Documents`}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{get children(){return[t(n.strong,{children:`Document created`}),` — a document you can access is created`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Document deleted`}),` — a document you choose is deleted`]}}),`
`]}}),`
`,t(n.h3,{id:`guide-tasks`,children:`Tasks`}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{get children(){return[t(n.strong,{children:`Task created`}),` — a task you can access is created`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Status changed`}),`, `,t(n.strong,{children:`Priority changed`}),`, or `,t(n.strong,{children:`Any property changed`}),` — a task you choose changes`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Task is due`}),` — the due date of a task you can access arrives`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Task starts`}),` — the start date of a task you can access arrives`]}}),`
`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Task is due`}),` and `,t(n.strong,{children:`Task starts`}),` run at the time on the date, and the routine gets the task and which date arrived. A date without a time runs at 9:00 that day in `,t(n.strong,{children:`Your time zone`}),` from `,t(n.strong,{children:`Settings → Calendar`}),`. If you move the date, the routine runs at the new time only. It doesn't run for a date that is cleared, or for a task that is completed, canceled, or deleted by then. It also doesn't run for a date that has already passed when it is set. Use these triggers to act when a task's time arrives, for example to send the email the task is about or to post a reminder in a channel.`]}}),`
`,t(n.h3,{id:`guide-calls`,children:`Calls`}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{get children(){return[t(n.strong,{children:`Call started`}),` — a call you start begins. The routine gets the call and who has joined.`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Call ended`}),` — a call you joined ends. The routine gets the participants and the transcript.`]}}),`
`]}}),`
`,t(n.p,{get children(){return[`Message, mention, deletion, and task triggers can be limited to specific channels, documents, or tasks, or left open to everything you can access. For triggers, that means channels you are in and items you own or that are shared with you, your team, a project, or a channel you are in. A link that lets anyone open an item, or a public channel you haven't joined, doesn't count. Changes made by agents and bots do not fire triggers. A due or start date set by an agent or another routine still runs `,t(n.strong,{children:`Task is due`}),` and `,t(n.strong,{children:`Task starts`}),` when it arrives.`]}}),`
`,t(n.h3,{id:`guide-scheduled`,children:`Scheduled`}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Add trigger → Scheduled`}),` supports `,t(n.strong,{children:`Hourly`}),`, `,t(n.strong,{children:`Daily`}),`, `,t(n.strong,{children:`Weekly`}),`, `,t(n.strong,{children:`Monthly`}),`, and `,t(n.strong,{children:`Custom`}),` (cron). Schedules can also be typed in plain English, for example `,t(n.strong,{children:`every weekday at 9am`}),`.`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Run once`}),` runs the routine one time, for example `,t(n.strong,{children:`tomorrow 9am`}),` or `,t(n.strong,{children:`in 2 hours`}),`.`]}}),`
`,t(n.p,{get children(){return[`Recurring schedules use the time zone they were created in, which starts as `,t(n.strong,{children:`Your time zone`}),` from `,t(n.strong,{children:`Settings → Calendar`}),`. One-time runs use your browser's local time.`]}}),`
`,t(n.h2,{id:`guide-managing-routines`,children:`Managing routines`}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Routines`}),` in the Agents sidebar lists your routines with creator, status, model, and `,t(n.strong,{children:`Enabled`}),` toggle. Press `,r(i),`+`,r(a),` to search by name, creator, or model.`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Overview`}),` shows a routine's instructions, model, triggers, and next scheduled run. Changes save automatically. `,t(n.strong,{children:`Run now`}),` runs the routine immediately, including when it is disabled.`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Run options`}),` enables or disables the routine and copies its prompt. The menu next to the routine name duplicates or deletes it.`]}}),`
`,t(n.p,{get children(){return[`Your plan limits how many routines can be active at once: 10 on Free, 1,000 on Pro, 3,000 on Business, and 10,000 on Max. A routine is active while it is enabled and has an activity trigger or an upcoming scheduled run. Disabled routines and completed `,t(n.strong,{children:`Run once`}),` routines don't count. At the limit, disable or delete a routine before you enable another, or upgrade your plan in Billing settings.`]}}),`
`,t(n.h2,{id:`guide-run-history`,children:`Run history`}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Run History`}),` lists past runs with outcome, duration, and start time. Click a run to open its agent conversation. A notification appears on `,t(n.a,{href:`/docs/product/home`,children:`Home`}),` when a run finishes.`]}}),`
`,t(n.h2,{id:`guide-on-a-team`,children:`On a team`}),`
`,t(n.p,{get children(){return[`A routine belongs to one person. On a team it still belongs to its creator. Only they can open it, edit it, enable it, run it, or see its history. It runs with their permissions. `,t(n.strong,{children:`New email received`}),` watches their inboxes, and `,t(n.strong,{children:`@ mentioned in channel`}),` matches mentions of them.`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Share as template`}),`, in the menu next to the routine name, lets a teammate activate their own copy. That copy is a separate routine, owned by them, and it runs with their permissions. A copy of a routine that watches some inboxes watches all of the teammate's inboxes until they pick their own. A routine that was never shared tells teammates it belongs to someone else.`]}}),`
`,t(n.h2,{id:`guide-mcp`,children:`MCP`}),`
`,t(n.p,{get children(){return[`Agents and `,t(n.a,{href:`/docs/AI/mcp/overview`,children:`MCP clients`}),` manage routines with `,t(n.code,{children:`CreateRoutine`}),`, `,t(n.code,{children:`ListRoutines`}),`, `,t(n.code,{children:`ReadRoutine`}),`, and `,t(n.code,{children:`UpdateRoutine`}),`.`]}})]}function s(e={}){let{wrapper:r}=e.components||{};return r?t(r,n(e,{get children(){return t(o,e)}})):o(e)}export{s as default};