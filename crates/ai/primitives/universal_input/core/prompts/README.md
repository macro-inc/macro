# Extraction prompts

All editable classification and extraction instructions live in this folder.
Keep classification questions within Jev's 500-character limit; the intent
prompt contract test enforces it.
Describe intent boundaries in classification questions without copying behavior
baseline inputs into those questions; use independently authored phrases to
validate the rules rather than teaching the classifier each expected answer.

| Files | Used for |
| --- | --- |
| `classify_<intent>_prompt.txt` | Independent intent questions; opening action words strongly signal the requested destination. |
| `extract_search_unfiltered_query_prompt.txt` | Query-only search types retain unsupported filter clauses verbatim. |
| `extract_search_document_query_prompt.txt` | Document search keeps the topic: its author clause goes to `author`, and when documents were written or shared, which it cannot filter, is dropped. A query left holding only the author's names, from/by and the kind of item asked for (document, doc, file and their plurals) is cleared after extraction (`DocumentSearchSuggestions::without_author_echo`), since the fallback model ignores examples written into its instructions. |
| `search_document_examples.txt` | Worked document searches (draft `->` answer) the fallback model receives as earlier turns, which it follows: the request ("all the", "show me", the kind of item, who wrote, shared or sent it and when) leaves the query and the topic stays, including a lone noun before the sharer ("the invoice Person D sent me" keeps invoice). Turns added for shared or sent documents use topic words no live or measured draft uses; while they reused one, the model dropped that topic elsewhere. Clairic does not receive them. |
| `extract_fields_prompt.txt` | Shared instructions for generative content extraction. |
| `extract_<intent>_prompt.txt` | Intent-specific generative instructions. Search adds selected-field guidance and the applicable query prompt. |
| `typed_<intent>_<field>_prompt.txt` | Individual Clairic field instructions. Search uses the same per-type query prompts as generative extraction. |
| `typed_search_scope_prompt.txt` | First-stage search type selection only, shared by Clairic and the fallback model. It answers the category word alone ("standup notes from Sam" is notes), whatever author, topic or time follows it ("find documents written by Sam" is documents), and null when the draft names no category or only uses one in its topic. A draft that names no category but asks for what a person wrote, made, shared or sent answers what they did, in its words, from a listed set of verbs ("everything Sam wrote" is wrote), because Clairic can only answer words the draft holds; any other wording stays null. `SearchType::from_scope` reads those exact words: emailed as email, messaged, posted or said as messages, and the rest as documents, whose author is the person. |
| `search_<type>_<field>_prompt.txt` | Type-specific search filter guidance; field names and schemas derive from the selected Rust response model. |
| `temporal_prompt.txt` | Temporal facts, source-span rules, and structured examples. |
| `temporal_task_prompt.txt` | Task-specific deadline instructions appended to the temporal prompt. |
| `temporal_thread_prompt.txt` | Deadline, closure and event facts read from an email thread for Focus; never used by Command K. |
| `temporal_output_prompt.txt` | Output instruction preceding the generated temporal and thread fact schemas. |

Rust assembles these instructions with generated schemas and task-property data.
Prompt files are embedded at compile time; rebuild the harness after editing
them. See the [behavior baseline](../../eval/README.md) to compare live predictions.

Search type is selected first (or supplied by a manual Type choice), then only
that type's response schema is extracted. Add new search fields to the typed Rust
response model and supply field guidance here; the guidance coverage test fails
when a model field has no prompt. Task search status/priority choices come from
the frontend search picker catalog in `property_definitions`, not a prompt list.
