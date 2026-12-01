//! The view and its widgets. A field these types do not name is ignored, so a
//! view keeps decoding when the model adds one.

use crate::chart::{ChartKind, ChartSeries, ChartValue, MAX_CHART_LABELS, MAX_CHART_SERIES};
use crate::format::NumberFormat;
use crate::query::Query;
use crate::widgets::{
    CalloutTone, ChoiceOption, ComparisonOption, MAX_CHOICES, MAX_COMPARISON_OPTIONS, MAX_STATS,
    MAX_STEPS, MAX_SUMMARY_CHARS, MAX_TABLE_COLUMNS, MAX_TABLE_ROWS, MIN_CHOICES,
    MIN_COMPARISON_OPTIONS, StatItem, Step, TableColumn, TableValue,
};
use nutype::nutype;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;

/// The guidance on every generative widget's `summary`.
const SUMMARY: &str = "One sentence under 15 words naming what this shows, read by screen readers and shown where the widget cannot be drawn. Write it last.";

/// A top-level composed view: a flex column of widgets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct View {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub title: Option<String>,
    pub widgets: Vec<Widget>,
}

/// One block of a view. Layout is order-driven; nesting is achieved with the
/// `container` widget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Widget {
    /// Markdown text: the narrative between the other widgets. Its type is
    /// "md", never "markdown".
    Md { markdown: String },
    /// A chronological sequence of events. Great for "what happened" answers.
    Timeline {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        events: Vec<TimelineEvent>,
    },
    /// A list of workspace items, fetched by a filter query or given as a
    /// fixed set of entity references.
    #[serde(rename_all = "camelCase")]
    List {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        source: ListSource,
        /// Group rows by a facet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = GroupBy)]
        group_by: Option<GroupBy>,
        /// Cap the number of rows shown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = u32)]
        limit: Option<u32>,
    },
    /// A single channel message with surrounding context.
    #[serde(rename_all = "camelCase")]
    ChannelMessage {
        /// The channel the message belongs to.
        channel_id: String,
        /// The message to render.
        message_id: String,
    },
    /// A calendar agenda: the events grouped by day with their times, places
    /// and attendees, loaded live from the user's calendars. Use it whenever
    /// an answer is about calendar events instead of listing them in text.
    Events {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        events: Vec<AgendaEvent>,
    },
    /// Rich cards for the one to four specific items the answer is about: a
    /// document or spreadsheet, a database, an email thread, a calendar event,
    /// a project, a channel, a routine, a form or an initiative. Each card opens its
    /// item, and a routine's card can pause it or run it now. Use a list
    /// widget for longer sets.
    Cards {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        items: Vec<CardItem>,
    },
    /// Tags as coloured pills, nested to any depth: the user's tags, a
    /// taxonomy the answer proposes, or any other ontology of tags, each with
    /// what it is for. Use it whenever an answer is about tags, instead of a
    /// table or a list in markdown.
    Tags {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        tags: Vec<TagNode>,
    },
    /// Live cards on which the user answers coding agents' waiting
    /// permission requests and questions, and sees stalled sessions. Pass the
    /// items macro.agentSessions.updates() returned, unchanged, whenever it
    /// returns any: these cards are the only place the user can answer them.
    AgentUpdates { items: Vec<AgentUpdateItem> },
    /// A card on which the user mints a new token for a bot they manage and
    /// sees its secret, which never reaches you. Present it whenever the user
    /// asks for a bot token or credential.
    #[serde(rename_all = "camelCase")]
    BotCredential {
        /// The bot's id.
        bot_id: String,
        /// Where the token will be used, such as "github-webhook".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        label: Option<String>,
        /// RFC 3339 expiry; omit for a token that does not expire.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        expires_at: Option<String>,
    },
    /// A chart of numbers the program worked out from real data: amounts
    /// across categories, a trend over time, or the shares of one whole.
    /// Use it when the shape of the numbers is the answer; use stats for one
    /// to six headline numbers and a table for exact values to look up.
    /// Never invent or estimate a value, and never draw a chart in markdown.
    /// The chart shows the numbers: give only the takeaway in prose, in a
    /// sentence or two. Chart a Macro database's rows with a saved query
    /// instead, which stays live.
    Chart {
        /// "bar" compares amounts across categories, a few dozen at most, or
        /// up to about 14 days; "line" shows a trend over time and suits more
        /// days than that, as do weekly buckets; "area" shows a running total
        /// or a volume over time; "donut" shows the shares of one whole (two
        /// to eight parts of a total, as one series of non-negative values).
        kind: ChartKind,
        title: String,
        /// The points along the axis in order, one per value, or a donut's
        /// slices: calendar days as ISO dates ("2026-11-20") read as dates in
        /// calendar order, on a time axis for a line or area; any other text
        /// is one category each.
        #[schemars(length(min = 1, max = MAX_CHART_LABELS))]
        labels: Vec<String>,
        /// Each series is one set of bars, one line or one area; several get
        /// a legend.
        #[schemars(length(min = 1, max = MAX_CHART_SERIES))]
        series: Vec<ChartSeries>,
        /// What the numbers are and their scope, such as "Signups per week,
        /// last quarter".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        subtitle: Option<String>,
        /// true stacks the series into one bar or area per label, when they
        /// are parts of a total: bar and area charts of two or more series.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = bool)]
        stacked: Option<bool>,
        /// true lays the bars sideways, for long category names or a
        /// ranking: bar charts only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = bool)]
        horizontal: Option<bool>,
        /// How the values and the axis read; plain numbers when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = NumberFormat)]
        format: Option<NumberFormat>,
        /// A target drawn as a line across the chart, in the values' units;
        /// not for a donut.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<f64>")]
        #[specta(optional, type = f64)]
        goal: Option<ChartValue>,
        #[schemars(description = SUMMARY, length(max = MAX_SUMMARY_CHARS))]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        summary: Option<String>,
    },
    /// Exact values in rows and columns: records the reader looks up or
    /// compares field by field, such as invoices with their dates and
    /// amounts. Use it instead of a markdown table. Don't use it for
    /// workspace items the reader opens (a list or cards widget), a trend (a
    /// chart), or options to weigh (a comparison). The table shows the
    /// values: don't restate them in prose.
    Table {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        /// The columns in order; each row gives one cell per column.
        #[schemars(length(min = 1, max = MAX_TABLE_COLUMNS))]
        columns: Vec<TableColumn>,
        /// The rows, sorted the way the reader will scan them, such as by
        /// date or largest first: in each, one cell per column, a number,
        /// text, or null for an empty cell.
        #[schemars(length(min = 1, max = MAX_TABLE_ROWS))]
        rows: Vec<Vec<Option<TableValue>>>,
        /// A note under the table: where the values come from, or what was
        /// left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        caption: Option<String>,
        #[schemars(description = SUMMARY, length(max = MAX_SUMMARY_CHARS))]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        summary: Option<String>,
    },
    /// One to six headline numbers shown large, each with a label and
    /// optionally its change, a sparkline or progress toward a target:
    /// totals, rates and counts that answer "how much" or "how are we
    /// doing". Use it for a single number rather than a chart, and a chart
    /// or table for many values to compare. Don't repeat the numbers in
    /// prose.
    Stats {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        #[schemars(length(min = 1, max = MAX_STATS))]
        items: Vec<StatItem>,
        #[schemars(description = SUMMARY, length(max = MAX_SUMMARY_CHARS))]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        summary: Option<String>,
    },
    /// Two to four options side by side for the user to weigh, such as
    /// plans, vendors, approaches or candidates, with your recommendation
    /// marked. Use it when the user decides between alternatives; use a
    /// table for many records with the same fields. Give only facts the data
    /// holds: leave one out, or say "Unknown", rather than fill it in. Don't
    /// restate the facts in prose: say which you recommend and why in a
    /// sentence.
    Comparison {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        #[schemars(length(min = MIN_COMPARISON_OPTIONS, max = MAX_COMPARISON_OPTIONS))]
        options: Vec<ComparisonOption>,
        #[schemars(description = SUMMARY, length(max = MAX_SUMMARY_CHARS))]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        summary: Option<String>,
    },
    /// Buttons for the user's pick whenever they must choose among concrete
    /// options (meeting times, vendors, plans, accounts) or decide before
    /// you act: present choices instead of asking in prose. A pick sends its
    /// reply as the user's next message, so end your turn after presenting
    /// it and wait. Don't use it to suggest follow-ups the user did not ask
    /// for.
    #[serde(rename_all = "camelCase")]
    Choices {
        /// The question, in one short sentence.
        prompt: String,
        #[schemars(length(min = MIN_CHOICES, max = MAX_CHOICES))]
        options: Vec<ChoiceOption>,
        /// true also lets the user type an answer of their own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = bool)]
        allow_other: Option<bool>,
        /// true lets the user pick several before sending: their picks'
        /// replies are sent together in one message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = bool)]
        multiple: Option<bool>,
        #[schemars(description = SUMMARY, length(max = MAX_SUMMARY_CHARS))]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        summary: Option<String>,
    },
    /// A highlighted note for the one thing the reader must not miss: a
    /// risk, a blocker, a deadline or a decision. Use it rarely, at most one
    /// in a view: an ordinary takeaway is a sentence of prose, and narrative
    /// is an md widget.
    Callout {
        /// "warning" for a real risk or something the user must check, and
        /// "danger" for a failure or a blocker, only then; "info" for
        /// context, "success" for something done, "tip" for a suggestion.
        tone: CalloutTone,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        /// The note: a sentence or two of plain markdown, with no inline code
        /// around numbers or names.
        markdown: String,
        #[schemars(description = SUMMARY, length(max = MAX_SUMMARY_CHARS))]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        summary: Option<String>,
    },
    /// A plan or checklist: steps in order, each with its status and
    /// optionally an owner and a due date, such as a rollout plan or what is
    /// done and what is left. Use it instead of a numbered list in markdown
    /// when steps have a status; past events are a timeline, and workspace
    /// tasks the user opens a list or cards widget.
    Steps {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        #[schemars(length(min = 1, max = MAX_STEPS))]
        items: Vec<Step>,
        #[schemars(description = SUMMARY, length(max = MAX_SUMMARY_CHARS))]
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        summary: Option<String>,
    },
    /// A nestable flex container of widgets.
    Container {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = Direction)]
        direction: Option<Direction>,
        /// Tailwind-ish gap step, 0-8. Defaults to 3.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<u8>", range(max = 8))]
        #[specta(optional, type = Gap)]
        gap: Option<Gap>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = bool)]
        wrap: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = Align)]
        align: Option<Align>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = Justify)]
        justify: Option<Justify>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[specta(optional, type = String)]
        title: Option<String>,
        children: Vec<Widget>,
    },
}

/// The space between a container's children, as a Tailwind-ish step.
#[nutype(
    validate(less_or_equal = 8),
    derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize),
    derive_unchecked(Type)
)]
pub struct Gap(u8);

/// One event of a timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct TimelineEvent {
    /// Human-readable timestamp, e.g. "9:32am" or "Yesterday".
    pub time: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub description: Option<String>,
    /// Links the event to a workspace entity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = EntityRef)]
    pub entity: Option<EntityRef>,
    /// true = upcoming/future event, rendered gray; omitted/false = past,
    /// rendered accent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = bool)]
    pub future: Option<bool>,
}

/// A calendar event an agenda lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgendaEvent {
    /// The eventId a calendar tool such as ListCalendarEvents returned.
    pub event_id: String,
    /// One instance of a recurring event: that instance's recurrenceId from
    /// ListCalendarEvents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub occurrence_key: Option<String>,
}

/// One item of macro.agentSessions.updates(); its other fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentUpdateItem {
    pub session: AgentSessionRef,
    pub session_name: String,
    pub harness: String,
    pub kind: AgentUpdateKind,
    pub since: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct AgentSessionRef {
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum AgentUpdateKind {
    Permission,
    Elicitation,
    ToolApproval,
    Stalled,
}

/// A workspace item a card shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct CardItem {
    #[serde(rename = "type")]
    pub item_type: CardItemType,
    /// The item's id exactly as a tool returned it: a document id (documents
    /// and spreadsheets), an email thread id, a calendar eventId, or a
    /// database, project, channel, routine, form or initiative id.
    pub id: String,
}

/// The kinds of workspace item a card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum CardItemType {
    Document,
    Database,
    EmailThread,
    CalendarEvent,
    Project,
    Channel,
    Routine,
    Form,
    Initiative,
}

/// One tag of an ontology and the narrower tags under it. A tag may exist
/// already, or be one the answer proposes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagNode {
    /// The tag's name. Name a narrower tag on its own: "bug" under "Type",
    /// not "Type/bug".
    pub label: String,
    /// One of the tag colours: red, tomato, orange, amber, yellow, green,
    /// teal, blue, indigo, purple, pink, gray. Gray when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub color: Option<String>,
    /// What the tag is for, in a few words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub description: Option<String>,
    /// For a tag that exists, the id ListTags or CreateTag returned: the tag
    /// then shows its current name and colour, and opens what is tagged with
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = String)]
    pub tag_id: Option<String>,
    /// The narrower tags under this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional, type = Vec<TagNode>)]
    pub children: Option<Vec<TagNode>>,
}

/// Where a list's items come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ListSource {
    /// The items a filter matches, fetched by the list itself.
    Query { query: Box<Query> },
    /// A fixed set of items. Each one shows, even one the list's query
    /// cannot return; a kind no card loads shows as an unavailable row.
    Items { entities: Vec<EntityRef> },
}

/// A reference to a workspace item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
pub struct EntityRef {
    pub id: String,
    #[serde(rename = "type")]
    pub entity_type: EntityType,
}

/// The kinds of workspace item a view can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    User,
    Chat,
    Channel,
    ChannelMessage,
    Document,
    Project,
    EmailThread,
    CalendarEvent,
    Team,
    Call,
    ForeignEntity,
    StaticFile,
    CrmCompany,
    CrmContact,
    CrmPipeline,
    Reminder,
    Skill,
    AgentSession,
    ScheduledAction,
    Initiative,
    Database,
    DatabaseRow,
    Form,
    ExternalChat,
    Email,
    Routine,
    ChannelThread,
}

/// The facet a list groups its rows by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    Date,
    EntityType,
    Project,
}

/// The axis a container lays its children along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Row,
    Col,
}

/// How a container aligns its children across its axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

/// How a container spaces its children along its axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Type)]
#[serde(rename_all = "snake_case")]
pub enum Justify {
    Start,
    Center,
    End,
    Between,
}
