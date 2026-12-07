import{t as e}from"./createDummyWorkspace-DFzOvYk2.js";import{t}from"./taskChannelHistory-CDivut7s.js";var n=`Prepare the customer proposal`;function r(){let r=e(`tasks`);return r.setData(`documents`,[{id:`brief`,title:`Customer brief`,body:`## Scope

Update the homepage and pricing page.

## Delivery

Share a first draft next week. Include one round of changes.`,tags:[`Customers`],comments:[]}]),r.setData(`emails`,e=>e.id===`dana`,{subject:`Proposal request`,sender:`Customer`,snippet:`Please send a proposal by Friday, with pricing and a delivery date.`,body:`Hi Julia,

Please send a proposal by Friday for the homepage and pricing page updates. Include the price and when you can deliver the first draft.

Thanks!`,replies:[],shared:`sales`}),r.setData(`tasks`,[{id:`proposal`,title:n,description:`Prepare a proposal with pricing and a delivery timeline.`,status:`In Progress`,priority:`High`,owner:`julia`,creator:`jacob`,channel:`sales`,tags:[`Customers`],relatedDocumentIds:[`brief`],steps:[],comments:[]}]),r.setData(`channels`,[{id:`sales`,messages:[{id:`request`,person:`jacob`,time:`9:10 AM`,body:`The customer wants the homepage and pricing page updated. Their request is attached.`,emailId:`dana`,documentId:`brief`},{id:`owner`,person:`julia`,time:`9:14 AM`,body:`I’ll draft the proposal. Can you review the pricing before we send it?`,taskId:`proposal`}]}]),r.setData(`channels`,e=>e.id===`sales`,`messages`,e=>[...e,...t(`sales`)]),r.setChannel(`sales`),r.open(`tasks`,`proposal`),r}export{r as t};