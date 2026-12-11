use crate::{
    Result, delegate_methods,
    search::{
        builder::{SearchQueryBuilder, SearchQueryConfig},
        properties::build_tag_filter,
        query::QueryKey,
        utils::should_wildcard_field_query_builder,
    },
};

use opensearch_query_builder::{
    BoolQuery, BoolQueryBuilder, QueryType, Script, ScriptQuery, WildcardQuery,
};
use opensearch_types::OpenSearchEntityType;
pub use opensearch_types::search::emails::{
    EmailLabelCondition, EmailSenderCondition, EmailTextCondition, EmailTextFields, NarrowedSender,
};

mod terms;

use terms::{MAX_TERM_CLAUSES, clauses, terms_query};

pub(crate) struct EmailSearchConfig;

impl SearchQueryConfig for EmailSearchConfig {
    const TITLE_KEY: &'static str = "subject";
    const ENTITY_INDEX: OpenSearchEntityType = OpenSearchEntityType::Emails;
}

/// Email-address fields matched explicitly, never as a character prefix.
/// The raw keyword-indexed addresses plus their `.parts` sub-fields, which
/// the `email_parts` analyzer splits into positioned segment tokens
/// (`jane.doe@mail.foo.com` indexes `jane`, `doe`, `mail`, `foo`, `com`).
/// A bare word matches only a whole segment, so `ali` won't match
/// `alice@example.com` and `immipart` won't match `immipartner.com`.
/// Dotted terms like `foo.com` are quoted into phrases and match any
/// in-order adjacent run of segments.
const EMAIL_KEYWORD_FIELDS: &[&str] = &[
    "sender",
    "reply_to",
    "recipients",
    "cc",
    "bcc",
    "sender.parts",
    "reply_to.parts",
    "recipients.parts",
    "cc.parts",
    "bcc.parts",
];

/// Domain Macro's own notification/digest emails are sent from. Those are
/// never signal, mirroring the Postgres `is_signal` heuristic. Kept in sync
/// with `email_utils::MACRO_NOTIFICATION_SENDER_DOMAIN`, which is not imported
/// so this crate stays free of the email HTML tooling that crate pulls in.
const MACRO_NOTIFICATION_SENDER_DOMAIN: &str = "notification.macro.com";

/// Matches messages whose `sender` is any address at
/// [`MACRO_NOTIFICATION_SENDER_DOMAIN`].
fn macro_notification_sender_query<'a>() -> QueryType<'a> {
    QueryType::WildCard(WildcardQuery::new(
        "sender",
        format!("*@{MACRO_NOTIFICATION_SENDER_DOMAIN}"),
        true,
        None,
    ))
}

/// Text-analyzed fields. Matched as a prefix so `scri` matches `script`.
const EMAIL_TEXT_FIELDS: &[&str] = &[
    "subject",
    "content",
    "sender_name",
    "recipient_names",
    "cc_names",
    "bcc_names",
];

/// The address fields and the text fields of `part`, as [`terms_query`] matches them.
fn fields_of(part: EmailTextFields) -> (&'static [&'static str], &'static [&'static str]) {
    match part {
        EmailTextFields::Any => (EMAIL_KEYWORD_FIELDS, EMAIL_TEXT_FIELDS),
        EmailTextFields::Subject => (&[], &["subject"]),
        EmailTextFields::From => (&["sender", "sender.parts"], &["sender_name"]),
        EmailTextFields::To => (
            &[
                "recipients",
                "cc",
                "bcc",
                "recipients.parts",
                "cc.parts",
                "bcc.parts",
            ],
            &["recipient_names", "cc_names", "bcc_names"],
        ),
        EmailTextFields::Cc => (&["cc", "cc.parts"], &["cc_names"]),
        EmailTextFields::Bcc => (&["bcc", "bcc.parts"], &["bcc_names"]),
    }
}

/// A message's sent time, read as the unified sort reads it.
const SENT_AT_MILLIS: &str = "doc['sent_at_millis'].value.toInstant().toEpochMilli()";

const SENT_AT_FIELD: &str = "sent_at_millis";

/// Messages sent at or after `after_millis` and before `before_millis`; mail
/// with no sent time never matches. A range query on a date field fails the
/// whole request under the plain highlighter unified search uses (OpenSearch
/// 3.5), indexed or not, so the bounds are a script over the doc values.
fn sent_between_query<'a>(
    after_millis: Option<i64>,
    before_millis: Option<i64>,
) -> Option<QueryType<'a>> {
    if after_millis.is_none() && before_millis.is_none() {
        return None;
    }
    let mut conditions = vec!["doc['sent_at_millis'].size() > 0".to_string()];
    let mut params = serde_json::Map::new();
    if let Some(after) = after_millis {
        conditions.push(format!("{SENT_AT_MILLIS} >= params.after"));
        params.insert("after".to_string(), after.into());
    }
    if let Some(before) = before_millis {
        conditions.push(format!("{SENT_AT_MILLIS} < params.before"));
        params.insert("before".to_string(), before.into());
    }
    let script = Script::new(conditions.join(" && ")).params(serde_json::Value::Object(params));
    Some(ScriptQuery::new(script).into())
}

/// `matched`, the query of the `from:` condition `narrowed` narrows, split in
/// three: mail from the sender's own address in one of its threads, mail from
/// anyone else, and mail without a sent time, each as `matched` alone meets
/// it. Mail without a sent time sorts by when it was indexed, which the
/// threads, read by sent time, do not bound. Lucene leads each part with its
/// cheapest clause, the thread ids and the sender's own postings, so none
/// reads a busy sender's mail message by message; one filter of all beside
/// `matched` would.
fn narrowed_query<'a>(matched: QueryType<'a>, narrowed: &NarrowedSender) -> QueryType<'a> {
    let mut in_threads = BoolQueryBuilder::new();
    in_threads.must(matched.clone());
    in_threads.filter(QueryType::terms(
        "entity_id",
        narrowed.thread_ids.iter().cloned(),
    ));
    let mut from_others = BoolQueryBuilder::new();
    from_others.must(matched.clone());
    from_others.must_not(QueryType::term("sender", narrowed.address.clone()));
    let mut unsent = BoolQueryBuilder::new();
    unsent.must(matched);
    unsent.must_not(QueryType::Exists(SENT_AT_FIELD.into()));
    let mut any = BoolQueryBuilder::new();
    any.minimum_should_match(1);
    any.should(in_threads.build().into());
    any.should(from_others.build().into());
    any.should(unsent.build().into());
    any.build().into()
}

pub(crate) struct EmailQueryBuilder {
    inner: SearchQueryBuilder<EmailSearchConfig>,
    /// The inboxes the caller reads: their own and those delegated to them.
    /// Unused when `ids_only`.
    inbox_link_ids: Vec<String>,
    /// Threads every hit must belong to, on top of the access filter
    required_thread_ids: Vec<String>,
    /// link ids to query over
    link_ids: Vec<String>,
    /// Links whose mail never matches, such as a mailbox being disconnected
    /// whose documents are not deleted yet
    exclude_link_ids: Vec<String>,
    /// The sender of the email message
    sender: Vec<String>,
    /// The cc of the email message
    cc: Vec<String>,
    /// The bcc of the email message
    bcc: Vec<String>,
    /// The recipients of the email message
    recipients: Vec<String>,
    /// The inboxes whose labels the caller may read: their own and the ones
    /// they manage. A label matches a message only in one of these.
    label_link_ids: Vec<String>,
    /// Labels to include (emails must have at least one)
    include_labels: Vec<String>,
    /// Labels to exclude (emails must not have any)
    exclude_labels: Vec<String>,
    /// Filter by importance. All filters (importance, include_labels, exclude_labels) are
    /// ANDed together. Contradictory combinations (e.g. importance=true with
    /// include_labels=["CATEGORY_PROMOTIONS"]) will return no results.
    importance: Option<bool>,
    /// When true, only search the subject field (for name-only search mode)
    subject_only: bool,
    /// Tag groups the thread must meet, each by any one of its option ids
    /// (definition-agnostic)
    tag_groups: Vec<Vec<String>>,
    /// Words or phrases matched against one part of each message
    text_conditions: Vec<EmailTextCondition>,
    /// Tags or labels each hit's thread must, or must not, carry
    label_conditions: Vec<EmailLabelCondition>,
    /// Senders each hit must, or must not, be from
    sender_condition: Option<EmailSenderCondition>,
    /// The one `from:` sender whose mail is narrowed to some of its threads
    narrowed_sender: Option<NarrowedSender>,
    /// Threads no hit may belong to
    exclude_thread_ids: Vec<String>,
    /// Only messages sent at or after this time, in epoch milliseconds
    sent_after_millis: Option<i64>,
    /// Only messages sent before this time, in epoch milliseconds
    sent_before_millis: Option<i64>,
}

impl EmailQueryBuilder {
    pub fn new(terms: Vec<String>) -> Self {
        Self {
            inner: SearchQueryBuilder::new(terms),
            inbox_link_ids: Vec::new(),
            required_thread_ids: Vec::new(),
            link_ids: Vec::new(),
            exclude_link_ids: Vec::new(),
            sender: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            recipients: Vec::new(),
            label_link_ids: Vec::new(),
            include_labels: Vec::new(),
            exclude_labels: Vec::new(),
            importance: None,
            subject_only: false,
            tag_groups: Vec::new(),
            text_conditions: Vec::new(),
            label_conditions: Vec::new(),
            sender_condition: None,
            narrowed_sender: None,
            exclude_thread_ids: Vec::new(),
            sent_after_millis: None,
            sent_before_millis: None,
        }
    }

    // Copy function signature from SearchQueryBuilder
    delegate_methods! {
        fn match_type(match_type: &str) -> Self;
        fn page(page: u32) -> Self;
        fn page_size(page_size: u32) -> Self;
        fn user_id(user_id: &str) -> Self;
        fn collapse(collapse: bool) -> Self;
        fn ids(ids: Vec<String>) -> Self;
        fn ids_only(ids_only: bool) -> Self;
    }

    pub fn inbox_link_ids(mut self, inbox_link_ids: Vec<String>) -> Self {
        self.inbox_link_ids = inbox_link_ids;
        self
    }

    /// The mail a search reaches: the messages in the caller's inboxes and
    /// the threads named by id, such as those shared with them, or with
    /// `ids_only` those threads alone. Mail is reached by the inbox holding
    /// it, never by its owner: an owner's inboxes are delegated one by one,
    /// and the owner's id would reach all of them.
    fn access_query<'a>(&'a self) -> Result<QueryType<'a>> {
        if self.inner.ids_only {
            return self.inner.build_filter_query(None);
        }

        let inboxes = QueryType::terms("link_id", self.inbox_link_ids.clone());
        if self.inner.ids.is_empty() {
            return Ok(inboxes);
        }

        let mut access = BoolQueryBuilder::new();
        access.minimum_should_match(1);
        access.should(QueryType::terms(
            EmailSearchConfig::ID_KEY,
            self.inner.ids.clone(),
        ));
        access.should(inboxes);
        Ok(access.build().into())
    }

    pub fn required_thread_ids(mut self, required_thread_ids: Vec<String>) -> Self {
        self.required_thread_ids = required_thread_ids;
        self
    }

    pub fn link_ids(mut self, link_ids: Vec<String>) -> Self {
        self.link_ids = link_ids;
        self
    }

    pub fn exclude_link_ids(mut self, exclude_link_ids: Vec<String>) -> Self {
        self.exclude_link_ids = exclude_link_ids;
        self
    }

    pub fn sender(mut self, sender: Vec<String>) -> Self {
        self.sender = sender;
        self
    }

    pub fn cc(mut self, cc: Vec<String>) -> Self {
        self.cc = cc;
        self
    }

    pub fn bcc(mut self, bcc: Vec<String>) -> Self {
        self.bcc = bcc;
        self
    }

    pub fn recipients(mut self, recipients: Vec<String>) -> Self {
        self.recipients = recipients;
        self
    }

    pub fn include_labels(mut self, include_labels: Vec<String>) -> Self {
        self.include_labels = include_labels;
        self
    }

    pub fn exclude_labels(mut self, exclude_labels: Vec<String>) -> Self {
        self.exclude_labels = exclude_labels;
        self
    }

    pub fn importance(mut self, importance: Option<bool>) -> Self {
        self.importance = importance;
        self
    }

    pub fn subject_only(mut self, subject_only: bool) -> Self {
        self.subject_only = subject_only;
        self
    }

    /// Tag groups every hit must meet, each by any one of its option ids.
    pub fn tag_groups(mut self, tag_groups: Vec<Vec<String>>) -> Self {
        self.tag_groups = tag_groups;
        self
    }

    pub fn text_conditions(mut self, text_conditions: Vec<EmailTextCondition>) -> Self {
        self.text_conditions = text_conditions;
        self
    }

    pub fn sender_condition(mut self, sender_condition: Option<EmailSenderCondition>) -> Self {
        self.sender_condition = sender_condition;
        self
    }

    pub fn label_link_ids(mut self, label_link_ids: Vec<String>) -> Self {
        self.label_link_ids = label_link_ids;
        self
    }

    /// Messages carrying any of `labels` in an inbox whose labels the caller
    /// may read. Labels people make are theirs, so a thread shared from
    /// someone else's inbox never carries them for the caller.
    fn carrying_labels<'a>(&'a self, labels: Vec<String>) -> QueryType<'a> {
        let mut carrying = BoolQueryBuilder::new();
        carrying.filter(QueryType::terms("labels", labels));
        carrying.filter(QueryType::terms("link_id", self.label_link_ids.clone()));
        QueryType::Bool(carrying.build())
    }

    pub fn label_conditions(mut self, label_conditions: Vec<EmailLabelCondition>) -> Self {
        self.label_conditions = label_conditions;
        self
    }

    pub fn narrowed_sender(mut self, narrowed_sender: Option<NarrowedSender>) -> Self {
        self.narrowed_sender = narrowed_sender;
        self
    }

    pub fn exclude_thread_ids(mut self, exclude_thread_ids: Vec<String>) -> Self {
        self.exclude_thread_ids = exclude_thread_ids;
        self
    }

    pub fn sent_between(mut self, after_millis: Option<i64>, before_millis: Option<i64>) -> Self {
        self.sent_after_millis = after_millis;
        self.sent_before_millis = before_millis;
        self
    }

    pub fn build_bool_query<'a>(&'a self) -> Result<BoolQueryBuilder<'a>> {
        // A search of typed conditions alone (`is:unread`, `from:ana`) has no
        // terms, so it carries only the filters below.
        // An unknown match type fails the search, as it does in every index.
        if !self.inner.terms.is_empty() {
            QueryKey::from_match_type(&self.inner.match_type)?;
        }
        let mut content_bool_query = BoolQueryBuilder::new();
        content_bool_query.filter(self.access_query()?);
        content_bool_query.filter(QueryType::term(
            "_index",
            EmailSearchConfig::ENTITY_INDEX.index_name(),
        ));

        // A name search matches its terms in the subject alone.
        let term_fields = if self.subject_only {
            EmailTextFields::Subject
        } else {
            EmailTextFields::Any
        };
        let terms = self.inner.terms.iter().map(|term| (term, term_fields));
        let conditions = self
            .text_conditions
            .iter()
            .map(|condition| (&condition.text, condition.fields));
        let sender_clauses = usize::from(self.sender_condition.is_some());
        // A narrowed condition runs three times, beside the thread ids, the
        // sender's own address and the sent time.
        let narrowed_clauses = self.narrowed_sender.as_ref().map_or(0, |narrowed| {
            let (keyword_fields, text_fields) = fields_of(EmailTextFields::From);
            2 * clauses(&narrowed.condition_text, keyword_fields, text_fields) + 3
        });
        let term_clauses: usize = terms
            .chain(conditions)
            .map(|(text, fields)| {
                let (keyword_fields, text_fields) = fields_of(fields);
                clauses(text, keyword_fields, text_fields)
            })
            .sum::<usize>()
            + sender_clauses
            + narrowed_clauses;
        // Each address filter a request lists is a clause of its own; the
        // excluded labels are two together: their names and the inboxes.
        let excluded_labels = if self.exclude_labels.is_empty() { 0 } else { 2 };
        let listed_filters = self.sender.len()
            + self.cc.len()
            + self.bcc.len()
            + self.recipients.len()
            + excluded_labels;
        let compact = term_clauses + listed_filters > MAX_TERM_CLAUSES;

        // In subject_only mode (name search), replace with a match on TITLE_KEY (subject).
        // Otherwise replace with simple_query_string across all email fields.
        if self.subject_only && !self.inner.terms.is_empty() {
            let title_query = self.inner.build_title_term_query()?;
            let mut inner = BoolQueryBuilder::new();
            inner.minimum_should_match(1);
            inner.should(title_query);
            content_bool_query.set_must(inner.build().into());
        } else if !self.inner.terms.is_empty() {
            content_bool_query.set_must(terms_query(
                &self.inner.terms,
                &self.inner.match_type,
                EMAIL_KEYWORD_FIELDS,
                EMAIL_TEXT_FIELDS,
                compact,
            ));
        }

        // A condition that must match scores and highlights like a term; one
        // that must not leaves its messages out.
        for condition in &self.text_conditions {
            let (keyword_fields, text_fields) = fields_of(condition.fields);
            let query = terms_query(
                std::slice::from_ref(&condition.text),
                &self.inner.match_type,
                keyword_fields,
                text_fields,
                compact,
            );
            if condition.exclude {
                content_bool_query.must_not(query);
            } else if let Some(narrowed) = self
                .narrowed_sender
                .as_ref()
                .filter(|narrowed| narrowed.narrows(condition))
            {
                content_bool_query.must(narrowed_query(query, narrowed));
            } else {
                content_bool_query.must(query);
            }
        }

        if let Some(condition) = &self.sender_condition {
            // The whole address, which is indexed lowercased: a phrase on its
            // `.parts` would also meet an address that only contains it.
            let from_any = QueryType::terms(
                "sender",
                condition
                    .addresses
                    .iter()
                    .map(|address| address.to_lowercase()),
            );
            if condition.exclude {
                content_bool_query.must_not(from_any);
            } else {
                content_bool_query.filter(from_any);
            }
        }

        for condition in &self.label_conditions {
            let mut carries = BoolQueryBuilder::new();
            carries.minimum_should_match(1);
            if !condition.labels.is_empty() {
                carries.should(self.carrying_labels(condition.labels.clone()));
            }
            if !condition.tag_option_ids.is_empty()
                && let Some(tags) =
                    build_tag_filter(std::slice::from_ref(&condition.tag_option_ids))
            {
                carries.should(tags);
            }
            if condition.exclude {
                if !condition.labels.is_empty() || !condition.tag_option_ids.is_empty() {
                    content_bool_query.must_not(QueryType::Bool(carries.build()));
                }
            } else {
                content_bool_query.filter(QueryType::Bool(carries.build()));
            }
        }

        if !self.exclude_thread_ids.is_empty() {
            content_bool_query.must_not(QueryType::terms(
                "entity_id",
                self.exclude_thread_ids.clone(),
            ));
        }

        if let Some(sent) = sent_between_query(self.sent_after_millis, self.sent_before_millis) {
            content_bool_query.filter(sent);
        }

        // CUSTOM ATTRIBUTES SECTION
        if !self.required_thread_ids.is_empty() {
            content_bool_query.filter(QueryType::terms(
                "entity_id",
                self.required_thread_ids.clone(),
            ));
        }

        // If link_ids are provided, add them to the query
        if !self.link_ids.is_empty() {
            content_bool_query.filter(QueryType::terms("link_id", self.link_ids.clone()));
        }

        if !self.exclude_link_ids.is_empty() {
            content_bool_query.must_not(QueryType::terms("link_id", self.exclude_link_ids.clone()));
        }

        if !self.sender.is_empty() {
            // Create new query for senders
            let senders_query = should_wildcard_field_query_builder("sender", &self.sender);
            content_bool_query.filter(senders_query);
        }

        if !self.cc.is_empty() {
            let ccs_query = should_wildcard_field_query_builder("cc", &self.cc);
            content_bool_query.filter(ccs_query);
        }

        if !self.bcc.is_empty() {
            // Create new query for bccs
            let bccs_query = should_wildcard_field_query_builder("bcc", &self.bcc);
            content_bool_query.filter(bccs_query);
        }

        if !self.recipients.is_empty() {
            let recipients_query =
                should_wildcard_field_query_builder("recipients", &self.recipients);
            content_bool_query.filter(recipients_query);
        }

        if !self.include_labels.is_empty() {
            content_bool_query.filter(self.carrying_labels(self.include_labels.clone()));
        }

        // Tag filter: nested clause(s) matching the option ids in
        // `properties.values`. Thread-level properties are denormalized onto
        // every message doc, so filtering per doc filters the thread.
        if let Some(nested) = build_tag_filter(&self.tag_groups) {
            content_bool_query.filter(nested);
        }

        if !self.exclude_labels.is_empty() {
            content_bool_query.must_not(self.carrying_labels(self.exclude_labels.clone()));
        }

        // Importance filter. Source of truth for the label logic is in
        // email/src/outbound/email_pg_repo/dynamic.rs (EmailLiteral::Importance).
        // Macro's own notification emails are always noise on top of that.
        match self.importance {
            Some(true) => {
                // Exclude emails that have depriority labels UNLESS they also have a priority label.
                let importance_exclude = BoolQuery::new()
                    .filter(QueryType::terms(
                        "labels",
                        [
                            "CATEGORY_UPDATES",
                            "CATEGORY_PROMOTIONS",
                            "CATEGORY_SOCIAL",
                            "CATEGORY_FORUMS",
                        ],
                    ))
                    .must_not(QueryType::terms(
                        "labels",
                        ["CATEGORY_PERSONAL", "SENT", "DRAFT"],
                    ));
                content_bool_query.must_not(QueryType::Bool(importance_exclude));
                content_bool_query.must_not(macro_notification_sender_query());
            }
            Some(false) => {
                // Only show deprioritized emails: must have a depriority label
                // AND must not have a priority label, or come from Macro's
                // own notification sender.
                let depriority_filter = BoolQuery::new()
                    .filter(QueryType::terms(
                        "labels",
                        [
                            "CATEGORY_UPDATES",
                            "CATEGORY_PROMOTIONS",
                            "CATEGORY_SOCIAL",
                            "CATEGORY_FORUMS",
                        ],
                    ))
                    .must_not(QueryType::terms(
                        "labels",
                        ["CATEGORY_PERSONAL", "SENT", "DRAFT"],
                    ));
                let noise_filter = BoolQuery::new()
                    .should(QueryType::Bool(depriority_filter))
                    .should(macro_notification_sender_query())
                    .minimum_should_match(1);
                content_bool_query.filter(QueryType::Bool(noise_filter));
            }
            None => {}
        }
        // END CUSTOM ATTRIBUTES SECTION

        Ok(content_bool_query)
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct EmailIndex {
    /// The id of the email thread
    pub entity_id: uuid::Uuid,
    /// The id of the email message
    pub message_id: uuid::Uuid,
    /// The sender of the email message
    pub sender: String,
    /// The display name of the sender
    #[serde(default)]
    pub sender_name: Option<String>,
    /// The reply-to address of the email message
    #[serde(default)]
    pub reply_to: Option<String>,
    /// The recipients of the email message
    pub recipients: Vec<String>,
    /// The display names of the recipients
    #[serde(default)]
    pub recipient_names: Vec<String>,
    /// The cc of the email message
    pub cc: Vec<String>,
    /// The display names of the cc contacts
    #[serde(default)]
    pub cc_names: Vec<String>,
    /// The bcc of the email message
    pub bcc: Vec<String>,
    /// The display names of the bcc contacts
    #[serde(default)]
    pub bcc_names: Vec<String>,
    /// The labels of the email message
    pub labels: Vec<String>,
    /// The link id of the email message
    pub link_id: String,
    /// The user id of the email message
    pub user_id: String,
    /// The subject of the email message
    pub subject: Option<String>,
    /// The sent at time of the email message, in milliseconds
    #[serde(default)]
    pub sent_at_millis: Option<i64>,
    /// When the message was last written, in milliseconds: the time a search
    /// sorts it by when it has no sent time.
    #[serde(default)]
    pub updated_at_millis: Option<i64>,
}

pub struct EmailSearchArgs {
    pub terms: Vec<String>,
    pub user_id: String,
    pub inbox_link_ids: Vec<String>,
    pub thread_ids: Vec<String>,
    pub required_thread_ids: Vec<String>,
    pub link_ids: Vec<String>,
    pub exclude_link_ids: Vec<String>,
    pub sender: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub recipients: Vec<String>,
    pub label_link_ids: Vec<String>,
    pub include_labels: Vec<String>,
    pub exclude_labels: Vec<String>,
    pub importance: Option<bool>,
    pub page: u32,
    pub page_size: u32,
    pub match_type: String,
    pub collapse: bool,
    pub ids_only: bool,
    pub subject_only: bool,
    pub tag_groups: Vec<Vec<String>>,
    pub text_conditions: Vec<EmailTextCondition>,
    pub label_conditions: Vec<EmailLabelCondition>,
    pub sender_condition: Option<EmailSenderCondition>,
    pub narrowed_sender: Option<NarrowedSender>,
    pub exclude_thread_ids: Vec<String>,
    pub sent_after_millis: Option<i64>,
    pub sent_before_millis: Option<i64>,
}

impl From<EmailSearchArgs> for EmailQueryBuilder {
    fn from(args: EmailSearchArgs) -> Self {
        EmailQueryBuilder::new(args.terms)
            .match_type(&args.match_type)
            .page_size(args.page_size)
            .page(args.page)
            .user_id(&args.user_id)
            .inbox_link_ids(args.inbox_link_ids)
            .ids(args.thread_ids)
            .required_thread_ids(args.required_thread_ids)
            .link_ids(args.link_ids)
            .exclude_link_ids(args.exclude_link_ids)
            .sender(args.sender)
            .cc(args.cc)
            .bcc(args.bcc)
            .recipients(args.recipients)
            .label_link_ids(args.label_link_ids)
            .include_labels(args.include_labels)
            .exclude_labels(args.exclude_labels)
            .importance(args.importance)
            .collapse(args.collapse)
            .ids_only(args.ids_only)
            .subject_only(args.subject_only)
            .tag_groups(args.tag_groups)
            .text_conditions(args.text_conditions)
            .label_conditions(args.label_conditions)
            .sender_condition(args.sender_condition)
            .narrowed_sender(args.narrowed_sender)
            .exclude_thread_ids(args.exclude_thread_ids)
            .sent_between(args.sent_after_millis, args.sent_before_millis)
    }
}

#[cfg(test)]
mod test;
