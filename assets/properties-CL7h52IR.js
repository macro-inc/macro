import{V as e,et as t}from"./cream-preview-DX971XbI.js";function n(t){let n={a:`a`,code:`code`,em:`em`,h2:`h2`,li:`li`,p:`p`,strong:`strong`,ul:`ul`,...t.components},{GuideGraphic:r}=n;return r||i(`GuideGraphic`,!0),[e(n.p,{get children(){return[`Macro uses properties to attach structured data to any `,e(n.em,{children:`entity`}),` (email, task, doc, CRM record, etc.). The properties system is unified across Blocks, so you can organize different content types using the same fields, or create different fields for different content types.`]}}),`
`,e(r,{kind:`tasks`,label:`A task keeps status, assignee, and its source conversation together.`}),`
`,e(n.p,{get children(){return[`On tasks, the default properties of Status, Priority, and Assignees are visible in this card to the right of the task. To add additional properties click `,e(n.code,{children:`Add property`}),`.`]}}),`
`,e(n.h2,{id:`supported-types`,children:`Supported types`}),`
`,e(n.p,{get children(){return[e(n.strong,{children:`Add property`}),` offers:`]}}),`
`,e(n.ul,{get children(){return[`
`,e(n.li,{get children(){return e(n.strong,{children:`Input`})}}),`
`,e(n.li,{get children(){return e(n.strong,{children:`Input (Number)`})}}),`
`,e(n.li,{get children(){return e(n.strong,{children:`Checkbox`})}}),`
`,e(n.li,{get children(){return e(n.strong,{children:`Date`})}}),`
`,e(n.li,{get children(){return e(n.strong,{children:`Time range`})}}),`
`,e(n.li,{get children(){return e(n.strong,{children:`Link`})}}),`
`,e(n.li,{get children(){return e(n.strong,{children:`Option`})}}),`
`,e(n.li,{get children(){return e(n.strong,{children:`Option (Number)`})}}),`
`,e(n.li,{get children(){return[e(n.strong,{children:`User`}),`, `,e(n.strong,{children:`Document`}),`, `,e(n.strong,{children:`Channel`}),`, `,e(n.strong,{children:`Project`}),`, `,e(n.strong,{children:`Chat`}),`, `,e(n.strong,{children:`Task`}),`, or `,e(n.strong,{children:`Email`})]}}),`
`,e(n.li,{get children(){return e(n.strong,{children:`Any Entity`})}}),`
`]}}),`
`,e(n.p,{get children(){return[e(n.strong,{children:`Link`}),`, `,e(n.strong,{children:`Option`}),`, `,e(n.strong,{children:`Option (Number)`}),`, and those entity types can be `,e(n.strong,{children:`Single`}),` or `,e(n.strong,{children:`Multi`}),`.`]}}),`
`,e(n.h2,{id:`system-vs-custom`,children:`System vs. custom`}),`
`,e(n.p,{get children(){return[`A property is either `,e(n.strong,{children:`system`}),` (built in and non-removable, like a task's Status) or `,e(n.strong,{children:`custom`}),` (something you add).`]}}),`
`,e(n.h2,{id:`personal-and-team-properties`,children:`Personal and team properties`}),`
`,e(n.p,{get children(){return[`In `,e(n.strong,{children:`Properties`}),`, personal fields and their values are visible only to their owner,
even on a shared task, document, or CRM record. Other people cannot change or remove
those values. Team fields are available to members of their owning team; changing
a value also requires edit access to the record. Activity follows the same privacy:
changes to a personal field are visible only to its owner, including previous values.`]}}),`
`,e(n.h2,{id:`pinned-properties`,children:`Pinned properties`}),`
`,e(n.p,{get children(){return[`You can pin properties to show them in the card on the right, or in the unified list. If a property is more like hidden metadata that you don't need to see, leave it hidden. Otherwise, pin it. Each block type has its own defaults. For example, tasks pin `,e(n.strong,{children:`Status`}),`, `,e(n.strong,{children:`Priority`}),`, and `,e(n.strong,{children:`Assignees`}),` out of the box.`]}}),`
`,e(n.h2,{id:`built-in-fields-by-block`,children:`Built-in fields by block`}),`
`,e(n.p,{children:`Some blocks ship with their own system properties:`}),`
`,e(n.ul,{get children(){return[`
`,e(n.li,{get children(){return[e(n.strong,{children:`Tasks`}),`: Status, Priority, Assignees, Due Date, Parent Task / Subtasks, Depends On, Effort, Story Points, and Relevant Docs, plus Companies and Contacts, which link a task to `,e(n.a,{href:`/crm#guide`,children:`Customers`}),` records, for people who can use Customers. See `,e(n.a,{href:`/tasks#guide`,children:`Tasks`}),`.`]}}),`
`,e(n.li,{get children(){return[e(n.strong,{children:`Documents`}),`: Owner, Folder, Created and Updated timestamps, plus assignable fields like a linked Task and urgency. See `,e(n.a,{href:`/documents#guide`,children:`Documents`}),`.`]}}),`
`,e(n.li,{get children(){return[e(n.strong,{children:`CRM companies (Customers)`}),`: a Last Interaction timestamp that updates automatically from synced workspace emails. A company's stage, owner, and revenue are on its `,e(n.a,{href:`/crm#guide-pipelines`,children:`pipeline`}),` entries. Uncopied legacy values remain readable on the company; archived values move to a pipeline when you restore the company.`]}}),`
`,e(n.li,{get children(){return[e(n.strong,{children:`CRM contacts & companies`}),`: Email, Name, Company, interaction timestamps, Domains, Email Sync, and more.`]}}),`
`]}}),`
`,e(n.h2,{id:`agent-access`,children:`Agent access`}),`
`,e(n.p,{get children(){return[`Agents read and write properties through the MCP entity tools: `,e(n.code,{children:`GetEntityProperties`}),` to read, `,e(n.code,{children:`SetEntityProperty`}),` to update (status, assignee, dates, custom fields), and `,e(n.code,{children:`ListEntities`}),` to browse. See `,e(n.a,{href:`/docs/AI/mcp/overview`,children:`MCP setup`}),` to connect your agent.`]}})]}function r(r={}){let{wrapper:i}=r.components||{};return i?e(i,t(r,{get children(){return e(n,r)}})):n(r)}function i(e,t){throw Error(`Expected `+(t?`component`:`object`)+" `"+e+"` to be defined: you likely forgot to import, pass, or provide it.")}export{r as default};