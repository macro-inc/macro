use super::*;
use async_trait::async_trait;
use cognition_core::{
    DecisionRequest, DecisionResponse, GenerateObjectRequest, GenerateObjectResponse,
};
use rootcause::Report;
use std::sync::Mutex;

struct Classifier {
    requests: Mutex<Vec<DecisionRequest>>,
    delay: Duration,
    fail: bool,
    relevant: &'static [&'static str],
}
#[async_trait]
impl Cognition for Classifier {
    async fn generate_object(
        &self,
        _: &MacroUserIdStr<'static>,
        _: GenerateObjectRequest,
    ) -> Result<GenerateObjectResponse, Report> {
        panic!("selection must not generate text")
    }
    async fn decide(
        &self,
        _: &MacroUserIdStr<'static>,
        request: DecisionRequest,
    ) -> Result<DecisionResponse, Report> {
        let probabilities = request
            .questions
            .iter()
            .map(|(key, question)| {
                // "Would the SDK entity <name> help with this request? …"
                let name = question.split_whitespace().nth(4).unwrap();
                let relevant = self.relevant.is_empty() || self.relevant.contains(&name);
                (key.clone(), if relevant { 0.9 } else { 0.1 })
            })
            .collect();
        self.requests.lock().unwrap().push(request);
        tokio::time::sleep(self.delay).await;
        if self.fail {
            return Err(rootcause::report!("unavailable"));
        }
        Ok(DecisionResponse { probabilities })
    }
}
fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|fixture@example.com").unwrap()
}

#[tokio::test]
async fn initial_delegate_keeps_ordinary_replay_and_ranks_once() {
    let classifier = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &["documents", "workspace", "activity", "email"],
    });
    let service: Arc<dyn Cognition> = classifier.clone();
    let request = RoutingRequest {
        latest: "Check recent documents and workspace activity",
        previous: None,
    };
    let cancel = CancellationToken::new();
    let ordinary =
        select_documentation(&user(), request, Some(&service), Guidance::Inline, &cancel).await;
    let ordinary_calls = classifier.requests.lock().unwrap().len();
    assert!(ordinary_calls > 0);

    let (replay, override_docs) =
        select_initial_delegate_documentation(&user(), request, Some(&service), &cancel).await;
    assert_eq!(replay.catalog, ordinary.catalog);
    assert_eq!(replay.entities, ordinary.entities);
    assert_eq!(
        classifier.requests.lock().unwrap().len(),
        2 * ordinary_calls
    );

    let rendered = override_docs.expect("complete ranking").render();
    assert!(rendered.contains("whose index is missing, even if its area guide is present"));
    assert!(rendered.contains(entity_guide("email").unwrap()));
    assert!(rendered.len() <= ROUTED_DOCUMENTATION_BYTES);

    let (replay, override_docs) =
        select_initial_delegate_documentation(&user(), request, None, &cancel).await;
    assert!(override_docs.is_none());
    assert_eq!(
        replay.render(),
        select_documentation(&user(), request, None, Guidance::Inline, &cancel)
            .await
            .render(),
    );
}

#[test]
fn initial_delegate_keeps_guide_when_a_large_index_drops_out() {
    let email = SdkDocumentation {
        name: "email".to_owned(),
        description: "Email".to_owned(),
        guide: Some("Search with a nonblank query.".to_owned()),
        index: Some("x".repeat(ROUTED_DOCUMENTATION_BYTES - MIN_SYMBOL_REFERENCES_BYTES)),
    };
    let mut ranking = Ranking {
        entities: vec![&email],
        status: SelectionStatus::Selected,
        complete: true,
        batches: 1,
    };

    let catalog_bytes = ROUTED_DOCUMENTATION_BYTES - MIN_SYMBOL_REFERENCES_BYTES;
    let Ok(plan) = guide_first_sections(&ranking, catalog_bytes) else {
        panic!("the guide fits even when indexes have no remaining budget");
    };
    assert!(plan.indexed_entities.is_empty());
    assert!(
        plan.sections
            .concat()
            .contains("Search with a nonblank query.")
    );
    assert!(matches!(
        guide_first_sections(&ranking, ROUTED_DOCUMENTATION_BYTES),
        Err(GuideFirstFallback::MandatoryGuidesOverBudget { .. })
    ));

    ranking.complete = false;
    assert!(matches!(
        guide_first_sections(&ranking, catalog_bytes),
        Err(GuideFirstFallback::IncompleteRanking)
    ));
}

#[tokio::test]
async fn one_bounded_request_expands_only_selected_entities() {
    let classifier = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &["ai", "documents"],
    });
    let service: Arc<dyn Cognition> = classifier.clone();
    let result = select_documentation(
        &user(),
        RoutingRequest {
            latest: &"x".repeat(20000),
            previous: None,
        },
        Some(&service),
        Guidance::Inline,
        &CancellationToken::new(),
    )
    .await
    .render();
    // Unrouted turns carry area guidance in their prompt, not here.
    assert!(!result.contains(entity_guide("documents").unwrap()));
    assert!(result.contains("\n## ai\n"));
    assert!(result.contains("\n## documents\n"));
    assert!(!result.contains("\n## email\n"));
    assert!(result.contains("email:"));
    assert!(result.len() <= ROUTED_DOCUMENTATION_BYTES);
    let requests = classifier.requests.lock().unwrap();
    for request in requests.iter() {
        assert_eq!(request.input["userRequest"].as_str().unwrap().len(), 8000);
        request.validate().unwrap();
    }
}

#[tokio::test]
async fn errors_and_absent_provider_retain_catalog() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: true,
        relevant: &["ai", "documents"],
    });
    let fallback = select_documentation(
        &user(),
        RoutingRequest {
            latest: "request",
            previous: None,
        },
        None,
        Guidance::Inline,
        &CancellationToken::new(),
    )
    .await
    .render();
    assert_eq!(
        select_documentation(
            &user(),
            RoutingRequest {
                latest: "request",
                previous: None,
            },
            Some(&classifier),
            Guidance::Inline,
            &CancellationToken::new()
        )
        .await
        .render(),
        fallback
    );
    assert!(fallback.ends_with("</macro_sdk>\n"));
}
#[tokio::test]
async fn deadline_and_cancellation_fall_back_without_waiting_for_provider() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::from_secs(30),
        fail: false,
        relevant: &["ai", "documents"],
    });
    let fallback = select_documentation(
        &user(),
        RoutingRequest {
            latest: "request",
            previous: None,
        },
        None,
        Guidance::Inline,
        &CancellationToken::new(),
    )
    .await
    .render();
    let result = tokio::time::timeout(
        Duration::from_millis(1500),
        select_documentation(
            &user(),
            RoutingRequest {
                latest: "request",
                previous: None,
            },
            Some(&classifier),
            Guidance::Inline,
            &CancellationToken::new(),
        ),
    )
    .await
    .unwrap()
    .render();
    assert_eq!(result, fallback);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = tokio::time::timeout(
        Duration::from_millis(50),
        select_documentation(
            &user(),
            RoutingRequest {
                latest: "request",
                previous: None,
            },
            Some(&classifier),
            Guidance::Inline,
            &cancel,
        ),
    )
    .await
    .unwrap()
    .render();
    assert_eq!(result, fallback);
}

#[tokio::test]
async fn task_documentation_returns_every_relevant_entity_within_budget() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &["ai", "documents"],
    });
    let catalog = sdk_documentation();
    let result = documentation_for_task(
        &user(),
        "summarize my recent documents",
        Some(&classifier),
        &CancellationToken::new(),
    )
    .await;
    assert_eq!(result.status, SelectionStatus::Selected);
    let mut names: Vec<_> = result
        .entities
        .iter()
        .map(|doc| doc.name.as_str())
        .collect();
    names.sort();
    assert_eq!(names, ["ai", "documents"]);
    let index = |name: &str| {
        catalog
            .iter()
            .find(|entry| entry.name == name)
            .unwrap()
            .index
            .clone()
    };
    assert_eq!(result.entities[0].index, index("ai"));
    assert_eq!(result.entities[1].index, index("documents"));
    assert!(result.omitted.is_empty());
}

#[tokio::test]
async fn task_documentation_stays_within_budget_and_names_omissions() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &[],
    });
    let result = documentation_for_task(
        &user(),
        "everything",
        Some(&classifier),
        &CancellationToken::new(),
    )
    .await;
    let bytes: usize = result
        .entities
        .iter()
        .map(|doc| doc.index.as_ref().unwrap().len())
        .sum();
    assert!(bytes <= 32 * 1024);
    assert!(!result.omitted.is_empty());
    assert_eq!(
        result.entities.len() + result.omitted.len(),
        sdk_documentation().len()
    );
}

#[tokio::test]
async fn task_documentation_reports_why_nothing_was_selected() {
    let result = documentation_for_task(&user(), "anything", None, &CancellationToken::new()).await;
    assert_eq!(result.status, SelectionStatus::Unconfigured);
    assert!(result.entities.is_empty());
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: true,
        relevant: &[],
    });
    let result = documentation_for_task(
        &user(),
        "anything",
        Some(&classifier),
        &CancellationToken::new(),
    )
    .await;
    assert_eq!(result.status, SelectionStatus::ProviderError);
    assert!(result.entities.is_empty());
}

#[test]
fn symbol_references_stay_within_one_result_budget() {
    // The largest references, requested together, overflow one result: the
    // first is read and the rest are named for another request.
    let symbols: Vec<String> = [
        "NotifEvent",
        "calendar.CalendarEvent",
        "email.CalendarEvent",
        "CallRecord",
        "storage.CallRecord",
        "EmailFilters",
        "Document",
        "Database",
        "Channel",
        "Task",
    ]
    .map(String::from)
    .to_vec();
    let result = read_symbols(&symbols);
    let bytes: usize = result
        .references
        .iter()
        .map(|reference| reference.reference.len())
        .sum();
    assert!(bytes <= 32 * 1024);
    assert_eq!(result.references[0].symbol, "NotifEvent");
    assert!(!result.omitted.is_empty());
    assert_eq!(
        result.references.len() + result.omitted.len(),
        symbols.len()
    );
    assert!(result.unknown.is_empty());
}

#[tokio::test]
async fn routed_turns_bring_each_selected_entitys_guidance_with_its_index() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &["databases"],
    });
    let result = select_documentation(
        &user(),
        RoutingRequest {
            latest: "how many rows in Leads have revenue over 10k?",
            previous: None,
        },
        Some(&classifier),
        Guidance::Selected,
        &CancellationToken::new(),
    )
    .await
    .render();
    assert!(result.contains("\n## databases\n"));
    assert!(result.contains(entity_guide("databases").unwrap()));
    assert!(!result.contains(entity_guide("crm").unwrap()));
    assert!(result.len() <= ROUTED_DOCUMENTATION_BYTES);
}

#[test]
fn inline_guides_carry_every_area_but_the_search_guide() {
    let code = inline_guides(GuideHost::Code);
    let direct = inline_guides(GuideHost::Direct);
    for doc in sdk_documentation() {
        let Some(guide) = doc.guide.as_deref() else {
            continue;
        };
        assert_eq!(code.contains(guide), doc.name != "search", "{}", doc.name);
    }
    for doc in &GENERATED.entities {
        let Some(guide) = doc.guide.as_deref() else {
            continue;
        };
        assert_eq!(
            direct.contains(guide),
            !["search", "agentSessions", "tasks"].contains(&doc.name.as_str()),
            "{}",
            doc.name
        );
    }
    assert!(code.contains("check every database's tables"));
    assert!(direct.contains("A form for a channel is a poll:"));
}

#[test]
fn mcp_clients_get_the_database_crm_and_document_content_rules() {
    let mcp = mcp_guides();
    assert!(mcp.contains("check every database's tables"));
    assert!(mcp.contains("A pipeline is not a Macro database"));
    assert!(mcp.contains("<m-document-mention>"));
    assert!(mcp.contains("even when `CreateDocument` is called through the MCP server"));
    assert!(!mcp.contains("A form for a channel is a poll:"));
}

#[test]
fn every_entity_routes_on_a_use_when_sentence() {
    for doc in sdk_documentation() {
        assert!(doc.description.starts_with("Use when "), "{}", doc.name);
        assert!(doc.description.contains("; not "), "{}", doc.name);
    }
    assert!(search_guide().contains("macro.documents.search"));
}

#[tokio::test]
async fn entities_past_the_first_32_route_in_another_parallel_call() {
    let catalog = sdk_documentation();
    assert!(catalog.len() > 32);
    let in_second_call = catalog[32].name.as_str();
    let classifier = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: Vec::leak(vec![in_second_call]),
    });
    let service: Arc<dyn Cognition> = classifier.clone();

    let result = select_documentation(
        &user(),
        RoutingRequest {
            latest: "request",
            previous: None,
        },
        Some(&service),
        Guidance::Inline,
        &CancellationToken::new(),
    )
    .await
    .render();

    let sizes: Vec<usize> = classifier
        .requests
        .lock()
        .unwrap()
        .iter()
        .map(|request| request.questions.len())
        .collect();
    assert_eq!(sizes.len(), catalog.len().div_ceil(32));
    assert!(sizes.iter().all(|size| *size <= 32));
    assert_eq!(sizes.iter().sum::<usize>(), catalog.len());
    assert!(result.contains(catalog[32].index.as_deref().unwrap()));
}

/// Every session that sets up a routine reads these rules here, and the
/// routine drafter's brief carries this same guide.
#[test]
fn the_routines_guide_carries_the_rules_for_writing_a_routine() {
    let guide = entity_guide("routines").expect("routines has a guide");
    for rule in [
        "never bug-reports-archive",
        "never an id, and never an `ids` key",
        "through an `entity` knob",
        "never a text knob with its name, and never an id in the code",
        "Create nothing else.",
        "makes no task today",
        "weekday numbers start at 1 = Sunday",
        "check the whole routine with `macro.routines.check`",
        "`channel.message_posted`",
    ] {
        assert!(guide.contains(rule), "{rule}: {guide}");
    }
    assert!(inline_guides(GuideHost::Code).contains(guide));
}

/// A session that reads the routines guide reads the Compose Routines skill
/// right after it, without having to find it: code mode the skill's code
/// form, and a direct host, which can't run the skill's programs, its
/// routine-tools form.
#[test]
fn the_routines_guide_carries_the_compose_routines_skill_each_host_can_follow() {
    use system_skills::compose_routines;
    let skill = compose_routines::CODE.to_string();
    let direct_skill = compose_routines::DIRECT.to_string();
    let guide = entity_guide("routines").expect("routines has a guide");
    let routines = sdk_documentation()
        .iter()
        .find(|doc| doc.name == "routines")
        .expect("routines is in the catalog");
    // The catalog stays as generated; only the guides handed out add the skill.
    assert!(!guide.contains(&skill), "{guide}");
    assert_eq!(routines.guide.as_deref(), Some(guide));
    let carried = with_attached_skill(routines)
        .guide
        .expect("routines has a guide");
    assert_eq!(carried, format!("{guide}\n\n{skill}"));
    let code = inline_guides(GuideHost::Code);
    assert!(code.contains(&carried));
    assert!(!code.contains("# Without code"));
    assert!(!code.contains("`NameSearch` for a channel"));
    let direct = inline_guides(GuideHost::Direct);
    assert!(direct.contains(&format!("{guide}\n\n{direct_skill}")));
    assert!(!direct.contains("macro.routines.check(routine, { created })"));
}

#[tokio::test]
async fn a_routed_routine_request_brings_the_compose_routines_skill() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &["routines"],
    });
    let result = select_documentation(
        &user(),
        RoutingRequest {
            latest: "every Monday at 9, post the open bugs in #eng",
            previous: None,
        },
        Some(&classifier),
        Guidance::Selected,
        &CancellationToken::new(),
    )
    .await
    .render();
    assert!(result.contains(&system_skills::compose_routines::CODE.to_string()));
}

/// The skill rides on the routines guide without taking another entity's
/// place: neither the routed prompt's budget nor a `DescribeCodeTools`
/// budget counts it. Each budget is set to exactly what the entities take,
/// from the real generated docs, so the SDK growing never moves it.
#[test]
fn the_attached_skill_leaves_byte_budgets_to_the_entities() {
    let skill = system_skills::compose_routines::CODE.to_string();
    let ranked: Vec<&SdkDocumentation> = ["routines", "tasks", "channels"]
        .iter()
        .map(|name| {
            sdk_documentation()
                .iter()
                .find(|doc| doc.name == *name)
                .expect("the entity is in the catalog")
        })
        .collect();

    let spent = 100;
    let sections: usize = ranked
        .iter()
        .map(|doc| {
            let index = doc.index.as_ref().expect("the entity has an index");
            match &doc.guide {
                Some(guide) => format!("\n{index}\n{guide}\n").len(),
                None => format!("\n{index}").len(),
            }
        })
        .sum();
    let budget = spent + sections;
    let (routed, names) = routed_sections(
        ranked.iter().copied(),
        Guidance::Selected,
        spent,
        budget,
        budget,
    );
    assert_eq!(names, ["routines", "tasks", "channels"]);
    assert!(routed[0].ends_with(&format!("\n{skill}\n")));
    let (_, names) = routed_sections(
        ranked.iter().copied(),
        Guidance::Selected,
        spent,
        budget - 1,
        budget - 1,
    );
    assert_eq!(names, ["routines", "tasks"], "the budget is exact");

    let budget: usize = ranked.iter().map(|doc| documentation_size(doc)).sum();
    let (entities, omitted) = task_entities(ranked.iter().copied(), budget);
    assert!(omitted.is_empty(), "{omitted:?}");
    assert_eq!(entities.len(), 3);
    let carried = entities[0]
        .guide
        .as_deref()
        .expect("routines is selected with its guide");
    assert!(carried.ends_with(&skill));
    let (_, omitted) = task_entities(ranked.iter().copied(), budget - 1);
    assert_eq!(omitted, ["channels"], "the budget is exact");
}

#[test]
fn a_digest_keeps_only_the_named_methods_and_fields() {
    let digest = index_digest(&["EmailThread.messages", "Nope.nothing"], &["EmailThread"]);
    assert!(digest.starts_with("### EmailThread"), "{digest}");
    assert!(digest.contains("\nFields: "), "{digest}");
    assert!(digest.contains("- `EmailThread.messages`:"), "{digest}");
    assert!(!digest.contains("EmailThread.archive"), "{digest}");
    assert!(index_digest(&["Nope.nothing"], &["Nope"]).is_empty());
}

/// Ranks the `calendar` entity relevant only when the request it is shown
/// mentions a booking link, as Jev would.
struct BookingLinkClassifier;

#[async_trait]
impl Cognition for BookingLinkClassifier {
    async fn generate_object(
        &self,
        _: &MacroUserIdStr<'static>,
        _: GenerateObjectRequest,
    ) -> Result<GenerateObjectResponse, Report> {
        panic!("selection must not generate text")
    }

    async fn decide(
        &self,
        _: &MacroUserIdStr<'static>,
        request: DecisionRequest,
    ) -> Result<DecisionResponse, Report> {
        let mentions_booking_link = request.input.to_string().contains("booking link");
        let probabilities = request
            .questions
            .iter()
            .map(|(key, question)| {
                let name = question.split_whitespace().nth(4).unwrap();
                let relevant = mentions_booking_link && name == "calendar";
                (key.clone(), if relevant { 0.9 } else { 0.1 })
            })
            .collect();
        Ok(DecisionResponse { probabilities })
    }
}

#[tokio::test]
async fn a_follow_up_keeps_the_previous_requests_entities() {
    let classifier: Arc<dyn Cognition> = Arc::new(BookingLinkClassifier);

    let result = select_documentation(
        &user(),
        RoutingRequest {
            latest: "now do the same for the other one",
            previous: Some("switch my intro call booking link from Google Meet to a Macro call"),
        },
        Some(&classifier),
        Guidance::Inline,
        &CancellationToken::new(),
    )
    .await
    .render();

    assert!(result.contains("\n## calendar\n"));
}

#[tokio::test]
async fn select_documentation_expands_symbol_references_within_budget_deterministically() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &["tasks", "calendar"],
    });
    let first = select_documentation(
        &user(),
        RoutingRequest {
            latest: "summarize my open tasks and upcoming calendar meetings",
            previous: None,
        },
        Some(&classifier),
        Guidance::Inline,
        &CancellationToken::new(),
    )
    .await
    .render();
    let second = select_documentation(
        &user(),
        RoutingRequest {
            latest: "summarize my open tasks and upcoming calendar meetings",
            previous: None,
        },
        Some(&classifier),
        Guidance::Inline,
        &CancellationToken::new(),
    )
    .await
    .render();

    assert_eq!(
        first, second,
        "routed documentation must be byte-deterministic for prompt caching"
    );
    assert!(
        first.len() <= ROUTED_DOCUMENTATION_BYTES,
        "routed documentation exceeded budget: {} > {}",
        first.len(),
        ROUTED_DOCUMENTATION_BYTES
    );
    assert!(first.contains("\n## tasks\n"));
    assert!(first.contains("\n## calendar\n"));
    assert!(
        first.contains(SYMBOL_REFERENCES_HEADER),
        "expected dynamically expanded symbol references block"
    );
    // Round-robin across both Jev-selected entities loads real parameter/option/return
    // references from GENERATED.symbols for both `tasks` and `calendar`.
    assert!(
        first.contains("#### `TaskNamespace.") || first.contains("#### `TaskTemplateNamespace."),
        "expected tasks namespace method references in expanded docs"
    );
    assert!(
        first.contains("#### `CalendarNamespace."),
        "expected calendar namespace method references in expanded docs"
    );
    // Unselected entity references stay out.
    assert!(!first.contains("#### `EmailNamespace."));
}

#[tokio::test]
async fn large_entities_never_starve_symbol_references_and_include_qualified_types() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &["email", "calendar", "channels"],
    });
    for guidance in [Guidance::Inline, Guidance::Selected] {
        let result = select_documentation(
            &user(),
            RoutingRequest {
                latest: "triage my inbox, calendar meetings and channel messages",
                previous: None,
            },
            Some(&classifier),
            guidance,
            &CancellationToken::new(),
        )
        .await
        .render();

        assert!(
            result.len() <= ROUTED_DOCUMENTATION_BYTES,
            "{guidance:?} exceeded budget: {} > {}",
            result.len(),
            ROUTED_DOCUMENTATION_BYTES
        );
        let refs_idx = result
            .find(SYMBOL_REFERENCES_HEADER)
            .unwrap_or_else(|| panic!("{guidance:?} starved symbol references"));
        let refs_block = &result[refs_idx..];
        assert!(
            refs_block.len() >= MIN_SYMBOL_REFERENCES_BYTES / 2,
            "{guidance:?} symbol references unexpectedly tiny: {} bytes",
            refs_block.len()
        );
        assert!(
            refs_block.contains("#### `CalendarNamespace.occurrences`"),
            "{guidance:?} missing CalendarNamespace.occurrences"
        );
        assert!(
            refs_block.contains("#### `storage.CalendarOccurrence`"),
            "{guidance:?} missing storage.CalendarOccurrence"
        );
        assert!(
            refs_block.contains("#### `calendar.CalendarAttendee`"),
            "{guidance:?} missing calendar.CalendarAttendee"
        );
    }
}

#[tokio::test]
async fn tasks_calendar_workspace_expands_key_data_types_and_namespace_methods() {
    let classifier: Arc<dyn Cognition> = Arc::new(Classifier {
        requests: Mutex::new(vec![]),
        delay: Duration::ZERO,
        fail: false,
        relevant: &["tasks", "calendar", "workspace"],
    });
    for guidance in [Guidance::Inline, Guidance::Selected] {
        let result = select_documentation(
            &user(),
            RoutingRequest {
                latest: "daily brief of open tasks, calendar occurrences and recent workspace items",
                previous: None,
            },
            Some(&classifier),
            guidance,
            &CancellationToken::new(),
        )
        .await
        .render();

        assert!(
            result.len() <= ROUTED_DOCUMENTATION_BYTES,
            "{guidance:?} exceeded budget: {} > {}",
            result.len(),
            ROUTED_DOCUMENTATION_BYTES
        );
        for symbol in [
            "TaskSummary",
            "WorkspaceType",
            "WorkspaceItem",
            "WorkspaceEntry",
            "CalendarNamespace.occurrences",
            "storage.CalendarOccurrence",
            "calendar.CalendarAttendee",
        ] {
            let heading = format!("#### `{symbol}`");
            assert!(
                result.contains(&heading),
                "{guidance:?} missing expected symbol reference {heading}"
            );
        }
    }
}
