import{O as e,V as t,et as n,g as r}from"./cream-preview-DX971XbI.js";var i=e(`<kbd>cmd`),a=e(`<kbd>f`);function o(e){let n={a:`a`,code:`code`,h2:`h2`,li:`li`,p:`p`,strong:`strong`,ul:`ul`,...e.components};return[t(n.p,{get children(){return[`A project groups `,t(n.a,{href:`/tasks#guide`,children:`tasks`}),`. Each project has a status, priority, assignees, due date, a collaborative description, and a discussion thread.`]}}),`
`,t(n.h2,{id:`creating-a-project`,children:`Creating a project`}),`
`,t(n.p,{get children(){return[`Choose `,t(n.strong,{children:`Project`}),` from the `,t(n.strong,{children:`Create`}),` menu, or click `,t(n.strong,{children:`New project`}),` in the `,t(n.strong,{children:`Projects`}),` tab in Tasks. Enter a name and optional description, and set `,t(n.strong,{children:`Status`}),`, `,t(n.strong,{children:`Priority`}),`, `,t(n.strong,{children:`Assignees`}),`, and `,t(n.strong,{children:`Due date`}),`.`]}}),`
`,t(n.p,{get children(){return[`Projects are shared with your team by default. You can still keep one private: open `,t(n.strong,{children:`Share`}),` and set `,t(n.strong,{children:`Team access`}),` to `,t(n.strong,{children:`No team access`}),`.`]}}),`
`,t(n.h2,{id:`projects-tab`,children:`Projects tab`}),`
`,t(n.p,{get children(){return[`Open `,t(n.strong,{children:`Tasks`}),` and select `,t(n.strong,{children:`Projects`}),`. Press `,r(i),`+`,r(a),` to search. Group by status, priority, or assignee. Sort by updated or created date. Filter by status, priority, due date, or `,t(n.strong,{children:`Assigned to me`}),`.`]}}),`
`,t(n.p,{children:`Right-click a project to rename, set status or priority, share, or delete it.`}),`
`,t(n.h2,{id:`project-tabs`,children:`Project tabs`}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{get children(){return[t(n.strong,{children:`Overview`}),`: properties, description, and discussion. The description supports `,t(n.code,{children:`/`}),` commands and @mentions, and multiple people can edit it at once.`]}}),`
`,t(n.li,{get children(){return[t(n.strong,{children:`Tasks`}),`: the project's tasks as a list or board. `,t(n.strong,{children:`New task`}),` creates a task in the project. `,t(n.strong,{children:`Add existing tasks`}),` moves tasks into the project.`]}}),`
`]}}),`
`,t(n.p,{get children(){return[`A comment's `,t(n.strong,{children:`Copy link`}),` copies a link to it. Pasted into a document or message, the link becomes a mention of the project that opens it at that comment.`]}}),`
`,t(n.p,{get children(){return[`The side panel shows all project properties. If you can use `,t(n.a,{href:`/crm#guide`,children:`Customers`}),`, it also has `,t(n.strong,{children:`Companies`}),` and `,t(n.strong,{children:`Contacts`}),`, so you can link the project to the companies and people it's for; it then shows on their `,t(n.strong,{children:`Projects`}),` tab. Without access to Customers, you don't see them, even on a project that has them.`]}}),`
`,t(n.p,{get children(){return[`When a database or pipeline record names the project in a `,t(n.strong,{children:`Projects`}),` column, the side panel also lists it under `,t(n.strong,{children:`Referenced by`}),`, with the database or pipeline it is in. Only records you can open are listed, up to 200 from databases and 200 from pipelines. Click a record to open it:`]}}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{children:`A deal opens on its company's page, and a pipeline record for a contact on the contact's page.`}),`
`,t(n.li,{children:`A record in a pipeline that tracks neither opens that pipeline.`}),`
`,t(n.li,{children:`A database record opens in its database, at the record.`}),`
`]}}),`
`,t(n.h2,{id:`adding-tasks`,children:`Adding tasks`}),`
`,t(n.p,{get children(){return[`Set a task's `,t(n.strong,{children:`Project`}),` property from the pill under the task title, the `,t(n.strong,{children:`Project`}),` column in the task list, or `,t(n.strong,{children:`Add to project…`}),` in the right-click menu. Select multiple tasks to move them together.`]}}),`
`,t(n.p,{children:`A task belongs to one project. Adding it to another project moves it.`}),`
`,t(n.p,{children:`Deleting a project does not delete its tasks.`}),`
`,t(n.h2,{id:`agents`,children:`Agents`}),`
`,t(n.p,{get children(){return[`Assign an `,t(n.a,{href:`/agents#guide`,children:`agent`}),` to a project and it starts a session for each task added to that project afterward. Tasks already in the project are not started. A coding agent can open a pull request from that session, and the task links to it.`]}}),`
`,t(n.h2,{id:`sharing`,children:`Sharing`}),`
`,t(n.p,{get children(){return[`Project assignees get edit access. `,t(n.strong,{children:`Share`}),` invites people, sets team access, and copies a link. Sharing a project to a channel posts a card that opens it.`]}})]}function s(e={}){let{wrapper:r}=e.components||{};return r?t(r,n(e,{get children(){return t(o,e)}})):o(e)}export{s as default};