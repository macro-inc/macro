//! The service flow with fake masking, translators and caches. Masking and the
//! reply checks are tested in the lexical service.
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;

use super::*;

/// Uppercases ASCII letters outside tags: changes every word, keeps all markup.
fn upper(part: &str) -> String {
    let mut inside = false;
    part.chars()
        .map(|value| {
            match value {
                '<' => inside = true,
                '>' => inside = false,
                _ => {}
            }
            if inside {
                value
            } else {
                value.to_ascii_uppercase()
            }
        })
        .collect()
}

#[derive(Default)]
struct MemoryCache(Mutex<HashMap<String, String>>);

impl TranslationCache for MemoryCache {
    type Err = std::io::Error;
    async fn get(&self, key: &str) -> Result<Option<String>, Self::Err> {
        Ok(self
            .0
            .lock()
            .map_err(|_| std::io::Error::other("poisoned"))?
            .get(key)
            .cloned())
    }
    async fn put(&self, key: &str, value: &str) -> Result<(), Self::Err> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("poisoned"))?
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }
}

struct FailingCache;

impl TranslationCache for FailingCache {
    type Err = std::io::Error;
    async fn get(&self, _key: &str) -> Result<Option<String>, Self::Err> {
        Err(std::io::Error::other("down"))
    }
    async fn put(&self, _key: &str, _value: &str) -> Result<(), Self::Err> {
        Err(std::io::Error::other("down"))
    }
}

struct Source(ContentFormat, String);

#[async_trait::async_trait]
impl TranslationSource for Source {
    async fn load(
        &self,
        _user: MacroUserIdStr<'static>,
        _message: &TranslationMessage,
    ) -> Result<StoredContent, TranslationError> {
        Ok(StoredContent {
            format: self.0,
            content: self.1.clone(),
        })
    }
}

/// Translation on or off for everyone, counting checks.
#[derive(Default)]
struct Rollout {
    off: bool,
    checks: AtomicUsize,
}

#[async_trait::async_trait]
impl TranslationRollout for Rollout {
    async fn enabled(&self, _user: &MacroUserIdStr<'static>) -> bool {
        self.checks.fetch_add(1, Ordering::SeqCst);
        !self.off
    }
}

/// One part per paragraph; a reply containing `BAD` fails the check.
#[derive(Default)]
struct Paragraphs {
    formats: Mutex<Vec<MaskFormat>>,
    unmasks: AtomicUsize,
}

#[async_trait::async_trait]
impl TextMasking for Paragraphs {
    async fn mask(
        &self,
        format: MaskFormat,
        content: &str,
        _max_part_chars: usize,
    ) -> Result<Vec<String>, TranslationError> {
        self.formats.lock().unwrap().push(format);
        Ok(content.split("\n\n").map(str::to_owned).collect())
    }
    async fn unmask(
        &self,
        _format: MaskFormat,
        content: &str,
        replies: &[String],
        _max_part_chars: usize,
    ) -> Result<Unmasked, TranslationError> {
        self.unmasks.fetch_add(1, Ordering::SeqCst);
        assert_eq!(replies.len(), content.split("\n\n").count());
        let failed: Vec<usize> = replies
            .iter()
            .enumerate()
            .filter(|(_, reply)| reply.contains("BAD"))
            .map(|(index, _)| index)
            .collect();
        Ok(if failed.is_empty() {
            Unmasked::Content(replies.join("\n\n"))
        } else {
            Unmasked::FailedParts(failed)
        })
    }
}

struct Unavailable;

#[async_trait::async_trait]
impl TextMasking for Unavailable {
    async fn mask(
        &self,
        _format: MaskFormat,
        _content: &str,
        _max_part_chars: usize,
    ) -> Result<Vec<String>, TranslationError> {
        Err(TranslationError::Preparation)
    }
    async fn unmask(
        &self,
        _format: MaskFormat,
        _content: &str,
        _replies: &[String],
        _max_part_chars: usize,
    ) -> Result<Unmasked, TranslationError> {
        Err(TranslationError::Preparation)
    }
}

/// Answers each call with `reply(call, part)`, counting calls.
struct Fake {
    calls: Arc<AtomicUsize>,
    reply: fn(usize, &str) -> Result<Option<TranslatedPart>, std::io::Error>,
}

impl Translator for Fake {
    const IDENTITY: TranslatorIdentity = TranslatorIdentity {
        model: "fake",
        version: "1",
    };
    type Err = std::io::Error;
    async fn translate(
        &self,
        _user: MacroUserIdStr<'static>,
        part: &str,
        _format: ContentFormat,
        _target: Language,
    ) -> Result<Option<TranslatedPart>, Self::Err> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        (self.reply)(call, part)
    }
}

fn translated(_: usize, part: &str) -> Result<Option<TranslatedPart>, std::io::Error> {
    Ok(Some(TranslatedPart::Translated(upper(part))))
}

fn build<C: TranslationCache>(
    cache: C,
    source: Source,
    masking: Arc<dyn TextMasking>,
    reply: fn(usize, &str) -> Result<Option<TranslatedPart>, std::io::Error>,
) -> (TranslationService<C, Fake>, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    (
        TranslationService::new(
            cache,
            Fake {
                calls: calls.clone(),
                reply,
            },
            Arc::new(source),
            masking,
            Arc::new(Rollout::default()),
        ),
        calls,
    )
}

fn request(message: TranslationMessage) -> TranslateRequest {
    TranslateRequest {
        message,
        target_language: "fr".to_owned(),
    }
}

fn channel() -> TranslateRequest {
    request(TranslationMessage::Channel {
        id: uuid::Uuid::nil(),
    })
}

fn email() -> TranslateRequest {
    request(TranslationMessage::Email {
        id: uuid::Uuid::nil(),
    })
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|reader@example.com").unwrap()
}

#[tokio::test]
async fn translates_once_then_answers_from_the_cache() {
    let masking = Arc::new(Paragraphs::default());
    let (service, calls) = build(
        MemoryCache::default(),
        Source(ContentFormat::Markdown, "Hello **world**\n\nBye".to_owned()),
        masking.clone(),
        translated,
    );
    let first = service.translate(user(), channel()).await.unwrap();
    assert_eq!(first.content.as_deref(), Some("HELLO **WORLD**\n\nBYE"));
    assert_eq!(first.format, ContentFormat::Markdown);
    let second = service.translate(user(), channel()).await.unwrap();
    assert_eq!(second.content, first.content);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(masking.unmasks.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn masks_each_stored_format_with_its_own_rules() {
    for (format, request, expected) in [
        (ContentFormat::Markdown, channel(), MaskFormat::Markdown),
        (ContentFormat::Markdown, email(), MaskFormat::EmailMarkdown),
        (ContentFormat::Html, email(), MaskFormat::EmailHtml),
    ] {
        let masking = Arc::new(Paragraphs::default());
        let (service, _) = build(
            MemoryCache::default(),
            Source(format, "<p>Hello</p>".to_owned()),
            masking.clone(),
            translated,
        );
        service.translate(user(), request).await.unwrap();
        assert_eq!(*masking.formats.lock().unwrap(), vec![expected]);
    }
}

#[tokio::test]
async fn sanitizes_restored_email_html() {
    let (service, _) = build(
        MemoryCache::default(),
        Source(
            ContentFormat::Html,
            "<p onclick=\"steal()\">Hello</p>".to_owned(),
        ),
        Arc::new(Paragraphs::default()),
        translated,
    );
    let response = service.translate(user(), email()).await.unwrap();
    assert_eq!(response.format, ContentFormat::Html);
    assert_eq!(response.content.as_deref(), Some("<p>HELLO</p>"));
}

#[tokio::test]
async fn retries_only_parts_that_fail_the_check_once() {
    // The second part fails the check on its first reply, then passes.
    let (service, calls) = build(
        MemoryCache::default(),
        Source(ContentFormat::Markdown, "One\n\nTwo".to_owned()),
        Arc::new(Paragraphs::default()),
        |call, part| {
            Ok(Some(TranslatedPart::Translated(
                if part == "Two" && call < 2 {
                    "BAD".to_owned()
                } else {
                    upper(part)
                },
            )))
        },
    );
    let response = service.translate(user(), channel()).await.unwrap();
    assert_eq!(response.content.as_deref(), Some("ONE\n\nTWO"));
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    let (service, calls) = build(
        MemoryCache::default(),
        Source(ContentFormat::Markdown, "One\n\nTwo".to_owned()),
        Arc::new(Paragraphs::default()),
        |_, part| {
            Ok(Some(TranslatedPart::Translated(if part == "Two" {
                "BAD".to_owned()
            } else {
                upper(part)
            })))
        },
    );
    assert!(matches!(
        service.translate(user(), channel()).await,
        Err(TranslationError::Provider)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn retries_a_provider_error_or_unreadable_reply_once() {
    for reply in [
        (|call, part| match call {
            0 => Err(std::io::Error::other("timeout")),
            _ => translated(call, part),
        }) as fn(usize, &str) -> Result<Option<TranslatedPart>, std::io::Error>,
        |call, part| match call {
            0 => Ok(None),
            _ => translated(call, part),
        },
    ] {
        let (service, calls) = build(
            FailingCache,
            Source(ContentFormat::Markdown, "Hello".to_owned()),
            Arc::new(Paragraphs::default()),
            reply,
        );
        let response = service.translate(user(), channel()).await.unwrap();
        assert_eq!(response.content.as_deref(), Some("HELLO"));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    // An unreadable reply, or a cut-off answer the adapter rejects, fails twice.
    for reply in [
        (|_, _| Ok(None)) as fn(usize, &str) -> Result<Option<TranslatedPart>, std::io::Error>,
        |_, _| Err(std::io::Error::other("the model did not finish its answer")),
    ] {
        let (service, calls) = build(
            MemoryCache::default(),
            Source(ContentFormat::Markdown, "Hello".to_owned()),
            Arc::new(Paragraphs::default()),
            reply,
        );
        assert!(matches!(
            service.translate(user(), channel()).await,
            Err(TranslationError::Provider)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}

#[tokio::test]
async fn already_in_target_and_letterless_messages() {
    let masking = Arc::new(Paragraphs::default());
    let (service, calls) = build(
        MemoryCache::default(),
        Source(ContentFormat::Markdown, "Bonjour\n\nSalut".to_owned()),
        masking.clone(),
        |call, part| {
            Ok(Some(if call == 0 {
                TranslatedPart::AlreadyInTarget
            } else {
                TranslatedPart::Translated(part.to_owned())
            }))
        },
    );
    let response = service.translate(user(), channel()).await.unwrap();
    assert!(response.already_in_target && response.content.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(masking.unmasks.load(Ordering::SeqCst), 0);

    let (service, calls) = build(
        MemoryCache::default(),
        Source(
            ContentFormat::Markdown,
            "👍 <ZQ8V3T/> &amp; <b k=\"AB12\">12</b>".to_owned(),
        ),
        Arc::new(Paragraphs::default()),
        translated,
    );
    let response = service.translate(user(), channel()).await.unwrap();
    assert!(response.already_in_target);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Text after an unclosed `<` or a bare `&` still counts.
    for content in ["5 <apples and oranges", "&nbsp a"] {
        let (service, calls) = build(
            MemoryCache::default(),
            Source(ContentFormat::Markdown, content.to_owned()),
            Arc::new(Paragraphs::default()),
            translated,
        );
        service.translate(user(), channel()).await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1, "{content}");
    }
}

#[tokio::test]
async fn fails_without_the_masking_service() {
    let (service, calls) = build(
        MemoryCache::default(),
        Source(ContentFormat::Html, "<p>Hello</p>".to_owned()),
        Arc::new(Unavailable),
        translated,
    );
    assert!(matches!(
        service.translate(user(), email()).await,
        Err(TranslationError::Preparation)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_oversized_part_is_too_long_before_any_call() {
    let (service, calls) = build(
        MemoryCache::default(),
        Source(ContentFormat::Markdown, "word ".repeat(12_000)),
        Arc::new(Paragraphs::default()),
        translated,
    );
    assert!(matches!(
        service.translate(user(), channel()).await,
        Err(TranslationError::TooLong)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn turned_off_for_the_caller_reads_and_translates_nothing() {
    /// Fails the test if the gate lets a request reach the cache or source.
    struct Untouched;
    impl TranslationCache for Untouched {
        type Err = std::io::Error;
        async fn get(&self, _key: &str) -> Result<Option<String>, Self::Err> {
            panic!("the cache was read for a caller with translation off")
        }
        async fn put(&self, _key: &str, _value: &str) -> Result<(), Self::Err> {
            panic!("the cache was written for a caller with translation off")
        }
    }
    #[async_trait::async_trait]
    impl TranslationSource for Untouched {
        async fn load(
            &self,
            _user: MacroUserIdStr<'static>,
            _message: &TranslationMessage,
        ) -> Result<StoredContent, TranslationError> {
            panic!("the message was read for a caller with translation off")
        }
    }
    let masking = Arc::new(Paragraphs::default());
    let rollout = Arc::new(Rollout {
        off: true,
        ..Rollout::default()
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let service = TranslationService::new(
        Untouched,
        Fake {
            calls: calls.clone(),
            reply: translated,
        },
        Arc::new(Untouched),
        masking.clone(),
        rollout.clone(),
    );
    let error = service.translate(user(), channel()).await.unwrap_err();
    assert!(matches!(error, TranslationError::Disabled));
    assert_eq!(rollout.checks.load(Ordering::SeqCst), 1);
    assert!(masking.formats.lock().unwrap().is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
