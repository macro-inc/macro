use super::convert::is_docx_key;

#[test]
fn docx_detection_accepts_mixed_case_extensions() {
    assert!(is_docx_key("uploads/report.DOCX"));
    assert!(is_docx_key("uploads/report.DoCx"));
}

#[test]
fn docx_detection_requires_the_final_extension() {
    assert!(!is_docx_key("uploads/report.docx.tmp"));
    assert!(!is_docx_key("uploads/docx"));
}

mod legacy_upgrade {
    //! Real LibreOfficeKit conversions of legacy Office fixtures, checked by
    //! opening the results in the engines that serve them, and of damaged
    //! copies of them, which must fail instead of waiting until the timeout.
    //!
    //! Needs LibreOffice (with Writer, Calc and Impress) on the host:
    //! `LOK_PATH=/usr/lib/libreoffice/program cargo test -p convert_service -- --ignored`.

    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::Duration;

    use shared_types::document::FileType;

    use crate::config::LokPath;
    use crate::process::convert::run_lok_conversion;
    use crate::utils::{conversion_timeout, get_lok_filter_from_file_types};

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/legacy")
            .join(name)
    }

    fn fonts() -> pptx_engine::font::FontDb {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/engines/pptx/pptx_engine/fonts");
        let mut db = pptx_engine::font::FontDb::new();
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .expect("pptx_engine fonts")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
            })
            .collect();
        files.sort();
        for file in files {
            db.register(std::fs::read(file).expect("font file"));
        }
        db
    }

    /// Upgrades a fixture and returns the OpenXML bytes.
    fn upgrade(name: &str, from: FileType, to: FileType) -> Vec<u8> {
        convert_bytes(&std::fs::read(fixture(name)).unwrap(), from, to)
    }

    fn convert_bytes(input_bytes: &[u8], from: FileType, to: FileType) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        convert_in(
            dir.path(),
            input_bytes,
            from,
            to,
            conversion_timeout(&from, &to),
        )
        .unwrap()
    }

    /// Converts `input_bytes` in the job folder `dir`, as the worker does.
    fn convert_in(
        dir: &Path,
        input_bytes: &[u8],
        from: FileType,
        to: FileType,
        max_wait: Duration,
    ) -> anyhow::Result<Vec<u8>> {
        let lok_path = LokPath::new().expect("set LOK_PATH to LibreOffice's program directory");
        let input = dir.join(format!("IN.{}", from.as_str()));
        let output = dir.join(format!("OUT.{}", to.as_str()));
        std::fs::write(&input, input_bytes).unwrap();

        let filter = get_lok_filter_from_file_types(&from, &to).unwrap();
        block_on(run_lok_conversion(
            "legacy-upgrade-test",
            lok_path.as_ref(),
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            to.as_str(),
            &filter,
            max_wait,
        ))?;
        Ok(std::fs::read(output)?)
    }

    /// Runs a conversion to the end on a current-thread runtime of its own, so
    /// the tests call it from plain threads and the conversion forks and logs
    /// on the calling thread (where a test's log subscriber is set).
    fn block_on<T>(conversion: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(conversion)
    }

    fn zip_part(bytes: &[u8], name: &str) -> String {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut part = archive
            .by_name(name)
            .unwrap_or_else(|_| panic!("missing part {name}"));
        let mut text = String::new();
        part.read_to_string(&mut text).unwrap();
        text
    }

    fn zip_names(bytes: &[u8]) -> Vec<String> {
        let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect()
    }

    fn assert_main_content_type(bytes: &[u8], content_type: &str) {
        let types = zip_part(bytes, "[Content_Types].xml");
        assert!(types.contains(content_type), "{types}");
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn doc_upgrades_to_a_docx_the_word_engine_lays_out() {
        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);

        assert_main_content_type(
            &docx,
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
        );
        let xml = zip_part(&docx, "word/document.xml");
        for text in [
            "Quarterly Memo",
            "twelve percent",
            "Launched the new editor",
            "Revenue",
            "Margin",
            "Café façade naïve",
        ] {
            assert!(xml.contains(text), "missing {text:?}");
        }
        // Bold run, table, page break, list numbering and the picture survive.
        assert!(
            xml.contains("<w:b/>") || xml.contains("<w:b "),
            "bold run lost"
        );
        assert!(xml.contains("<w:tbl>"), "table lost");
        assert!(xml.contains(r#"w:type="page""#), "page break lost");
        assert!(xml.contains("<w:numPr>"), "list numbering lost");
        assert!(
            zip_names(&docx)
                .iter()
                .any(|name| name.starts_with("word/media/")),
            "picture lost"
        );

        let document = docx_engine::Document::open(docx).expect("docx engine opens the upgrade");
        let layout = document.layout(&fonts());
        assert!(layout.pages.len() >= 2, "page break should give two pages");
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn ppt_upgrades_to_a_pptx_the_presentation_engine_renders() {
        let pptx = upgrade("deck.ppt", FileType::Ppt, FileType::Pptx);

        assert_main_content_type(
            &pptx,
            "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        );
        let names = zip_names(&pptx);
        assert!(
            names.iter().any(|name| name.starts_with("ppt/media/")),
            "picture lost"
        );
        assert!(
            names
                .iter()
                .any(|name| name.starts_with("ppt/notesSlides/")),
            "speaker notes lost"
        );

        let mut presentation =
            pptx_engine::Presentation::open(pptx.clone()).expect("pptx engine opens the upgrade");
        assert_eq!(presentation.slides().len(), 4);
        let fonts = fonts();
        for index in 0..presentation.slides().len() {
            presentation
                .render_slide(index, 320, &fonts)
                .unwrap_or_else(|e| panic!("slide {} failed to render: {e}", index + 1));
        }

        let slides: String = (1..=4)
            .map(|n| zip_part(&pptx, &format!("ppt/slides/slide{n}.xml")))
            .collect();
        for text in [
            "Board Update",
            "October 2026",
            "Revenue up 12%",
            "Three new customers",
            "Numbers",
            "Margin",
            "Shape text",
        ] {
            assert!(slides.contains(text), "missing {text:?}");
        }
        assert!(slides.contains("<a:tbl>"), "table lost");
        let notes: String = names
            .iter()
            .filter(|name| name.starts_with("ppt/notesSlides/") && name.ends_with(".xml"))
            .map(|name| zip_part(&pptx, name))
            .collect();
        assert!(notes.contains("Speaker notes survive"));
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn xls_upgrades_to_an_xlsx_with_formulas_and_sheets() {
        let xlsx = upgrade("budget.xls", FileType::Xls, FileType::Xlsx);

        assert_main_content_type(
            &xlsx,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
        );
        let workbook = zip_part(&xlsx, "xl/workbook.xml");
        assert!(workbook.contains(r#"name="Budget""#), "{workbook}");
        assert!(workbook.contains(r#"name="Notes""#), "{workbook}");

        let budget = zip_part(&xlsx, "xl/worksheets/sheet1.xml");
        for formula in ["SUM(B2:B13)", "SUM(D2:D13)", "B2-C2", "B13-C13"] {
            assert!(budget.contains(formula), "missing formula {formula}");
        }
        assert!(budget.contains(r#"<mergeCell ref="F1:H1""#), "merge lost");
        // Cached results are written so a reader shows values before recalculating.
        assert!(budget.contains("<v>15900</v>"), "total revenue cache lost");

        let notes = zip_part(&xlsx, "xl/worksheets/sheet2.xml");
        assert!(
            notes.contains("Budget!D15/Budget!B15"),
            "cross-sheet formula lost"
        );

        let strings = zip_part(&xlsx, "xl/sharedStrings.xml");
        for text in ["Month", "Revenue", "Merged header", "Total", "Finance"] {
            assert!(strings.contains(text), "missing {text:?}");
        }
        let styles = zip_part(&xlsx, "xl/styles.xml");
        assert!(styles.contains("#,##0.00"), "number format lost");
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn unreadable_input_fails_instead_of_hanging() {
        let lok_path = LokPath::new().expect("set LOK_PATH to LibreOffice's program directory");
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("IN.ppt");
        std::fs::write(&input, b"not a powerpoint file").unwrap();

        let result = block_on(run_lok_conversion(
            "legacy-upgrade-garbage",
            lok_path.as_ref(),
            input.to_str().unwrap(),
            dir.path().join("OUT.pptx").to_str().unwrap(),
            "pptx",
            "",
            Duration::from_secs(60),
        ));

        assert!(result.is_err());
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn a_conversion_past_its_timeout_is_killed_and_fails() {
        let lok_path = LokPath::new().expect("set LOK_PATH to LibreOffice's program directory");
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("IN.doc");
        std::fs::copy(fixture("memo.doc"), &input).unwrap();
        let output = dir.path().join("OUT.docx");

        let result = block_on(run_lok_conversion(
            "legacy-upgrade-timeout",
            lok_path.as_ref(),
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            "docx",
            "",
            Duration::from_millis(1),
        ));

        assert!(result.is_err());
        assert!(!output.exists());
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn a_conversion_its_caller_stops_waiting_for_is_still_killed_at_its_timeout() {
        let lok_path = LokPath::new().expect("set LOK_PATH to LibreOffice's program directory");
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("IN.doc");
        std::fs::copy(fixture("memo.doc"), &input).unwrap();
        let output = dir.path().join("OUT.docx");
        let filter = get_lok_filter_from_file_types(&FileType::Doc, &FileType::Docx).unwrap();
        let logs = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let writer = {
            let logs = logs.clone();
            move || LogWriter(logs.clone())
        };
        let subscriber = tracing_subscriber::fmt()
            .with_writer(writer)
            .with_ansi(false)
            .finish();

        // An HTTP client that disconnects drops its request's conversion. The
        // runtime runs on well past the time the conversion takes, so a child
        // left alive would write its output.
        tracing::subscriber::with_default(subscriber, || {
            block_on(async {
                let abandoned = tokio::time::timeout(
                    Duration::from_millis(50),
                    run_lok_conversion(
                        "legacy-upgrade-abandoned",
                        lok_path.as_ref(),
                        input.to_str().unwrap(),
                        output.to_str().unwrap(),
                        "docx",
                        &filter,
                        Duration::from_millis(300),
                    ),
                )
                .await;
                assert!(abandoned.is_err(), "conversion ended before it was dropped");
                tokio::time::sleep(Duration::from_secs(10)).await;
            });
        });

        let logs = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
        assert!(
            logs.contains("conversion timed out"),
            "no timeout logged: {logs}"
        );
        assert!(!output.exists(), "the dropped conversion's child ran on");
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn other_work_on_the_runtime_goes_on_while_a_conversion_waits() {
        let lok_path = LokPath::new().expect("set LOK_PATH to LibreOffice's program directory");
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("IN.doc");
        std::fs::copy(fixture("memo.doc"), &input).unwrap();
        let output = dir.path().join("OUT.docx");
        let filter = get_lok_filter_from_file_types(&FileType::Doc, &FileType::Docx).unwrap();
        let finished = Mutex::new(Vec::new());

        // The runtime has one thread, so a wait that blocked it would hold
        // the timer back until the conversion ended.
        let result = block_on(async {
            let conversion = async {
                let result = run_lok_conversion(
                    "legacy-upgrade-beside-other-work",
                    lok_path.as_ref(),
                    input.to_str().unwrap(),
                    output.to_str().unwrap(),
                    "docx",
                    &filter,
                    conversion_timeout(&FileType::Doc, &FileType::Docx),
                )
                .await;
                finished.lock().unwrap().push("conversion");
                result
            };
            let other = async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                finished.lock().unwrap().push("other");
            };
            tokio::join!(conversion, other).0
        });

        assert!(result.is_ok());
        assert_eq!(*finished.lock().unwrap(), ["other", "conversion"]);
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn conversions_leave_no_libreoffice_scratch_files_outside_the_job_folder() {
        // The worker only removes the job folder, and a child killed at its
        // timeout never runs LibreOffice's own scratch cleanup.
        let scratch = || {
            let mut names: Vec<_> = std::fs::read_dir(std::env::temp_dir())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("lu") && name.ends_with(".tmp"))
                .collect();
            names.sort();
            names
        };
        let before = scratch();

        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);
        convert_bytes(&docx, FileType::Docx, FileType::Pdf);

        assert_eq!(scratch(), before);
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn upgraded_docx_still_exports_to_pdf() {
        // The DOCX pipeline converts every Word upload to PDF, including upgrades.
        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);

        let pdf = convert_bytes(&docx, FileType::Docx, FileType::Pdf);

        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 1_000);
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn each_conversion_keeps_its_libreoffice_profile_in_its_job_folder() {
        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);
        let root = tempfile::tempdir().unwrap();
        let job = root.path().join("job");
        std::fs::create_dir(&job).unwrap();

        convert_in(
            &job,
            &docx,
            FileType::Docx,
            FileType::Pdf,
            Duration::from_secs(30),
        )
        .unwrap();

        assert!(
            job.join("lok-profile/user").is_dir(),
            "no profile in the job folder"
        );
        crate::utils::remove_job_folder(job.to_str().unwrap()).unwrap();
        assert!(!job.exists());
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn concurrent_conversions_start_without_crashing() {
        // The worker converts up to five messages at once; children that
        // shared one profile crashed while starting about once in 40.
        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);

        let failures: Vec<String> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..5)
                .map(|_| {
                    scope.spawn(|| {
                        (0..20)
                            .filter_map(|_| {
                                let dir = tempfile::tempdir().unwrap();
                                convert_in(
                                    dir.path(),
                                    &docx,
                                    FileType::Docx,
                                    FileType::Pdf,
                                    Duration::from_secs(30),
                                )
                                .err()
                                .map(|e| format!("{e:#}"))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|worker| worker.join().unwrap())
                .collect()
        });

        assert!(
            failures.is_empty(),
            "{} of 100 failed: {failures:?}",
            failures.len()
        );
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn a_timeout_logs_the_child_threads_before_killing_it() {
        let logs = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let writer = {
            let logs = logs.clone();
            move || LogWriter(logs.clone())
        };
        let subscriber = tracing_subscriber::fmt()
            .with_writer(writer)
            .with_ansi(false)
            .finish();
        // The forked child starts as a copy of this thread, under its name.
        let thread = std::fs::read_to_string("/proc/thread-self/comm").unwrap();
        let dir = tempfile::tempdir().unwrap();

        let result = tracing::subscriber::with_default(subscriber, || {
            convert_in(
                dir.path(),
                &std::fs::read(fixture("memo.doc")).unwrap(),
                FileType::Doc,
                FileType::Docx,
                Duration::ZERO,
            )
        });

        assert!(result.is_err());
        let logs = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
        let line = logs
            .lines()
            .find(|line| line.contains("conversion timed out"))
            .unwrap_or_else(|| panic!("no timeout logged: {logs}"));
        let (_, sites) = line
            .split_once("wait_sites=")
            .unwrap_or_else(|| panic!("no wait sites: {line}"));
        assert!(
            sites.contains(&format!("{} wchan=", thread.trim())),
            "{line}"
        );
    }

    struct LogWriter(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for LogWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// `docx` written again with only the entries `keep` accepts.
    fn rezipped(docx: &[u8], keep: impl Fn(&str) -> bool) -> Vec<u8> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let name = entry.name().unwrap().into_owned();
            if !keep(&name) {
                continue;
            }
            let mut content = Vec::new();
            entry.read_to_end(&mut content).unwrap();
            out.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut out, &content).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    /// Converts a damaged file and checks it fails on its own, well before the
    /// timeout: LibreOffice asks to repair such files, and an unanswered
    /// dialog holds the conversion until it is killed.
    fn assert_fails_before_its_timeout(input: &[u8], from: FileType, to: FileType) {
        let dir = tempfile::tempdir().unwrap();
        let max_wait = Duration::from_secs(60);
        let started = std::time::Instant::now();

        let result = convert_in(dir.path(), input, from, to, max_wait);

        let err = result.expect_err(&format!("a damaged {} converted", from.as_str()));
        assert!(
            err.downcast_ref::<crate::process::convert::ConvertError>()
                .is_some_and(crate::process::convert::ConvertError::is_conversion_failure),
            "damaged file must classify as a conversion failure: {err:?}"
        );
        assert!(
            started.elapsed() < max_wait / 2,
            "a damaged {} took {:?} to fail",
            from.as_str(),
            started.elapsed()
        );
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn a_truncated_docx_fails_instead_of_waiting_for_repair() {
        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);

        assert_fails_before_its_timeout(
            &docx[..docx.len() * 6 / 10],
            FileType::Docx,
            FileType::Pdf,
        );
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn a_docx_without_content_types_fails_instead_of_waiting_for_repair() {
        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);

        assert_fails_before_its_timeout(
            &rezipped(&docx, |name| name != "[Content_Types].xml"),
            FileType::Docx,
            FileType::Pdf,
        );
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn a_docx_without_package_relationships_fails_instead_of_waiting_for_repair() {
        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);

        assert_fails_before_its_timeout(
            &rezipped(&docx, |name| name != "_rels/.rels"),
            FileType::Docx,
            FileType::Pdf,
        );
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn a_truncated_doc_fails_instead_of_waiting_for_repair() {
        let doc = std::fs::read(fixture("memo.doc")).unwrap();

        assert_fails_before_its_timeout(&doc[..doc.len() * 6 / 10], FileType::Doc, FileType::Docx);
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn a_doc_holding_a_partial_docx_package_fails_instead_of_waiting_for_repair() {
        let docx = upgrade("memo.doc", FileType::Doc, FileType::Docx);
        let document_only = rezipped(&docx, |name| name == "word/document.xml");

        assert_fails_before_its_timeout(&document_only, FileType::Doc, FileType::Docx);
    }

    #[test]
    #[ignore = "needs LibreOfficeKit; see module docs"]
    fn upgraded_pptx_still_exports_to_pdf() {
        let pptx = upgrade("deck.ppt", FileType::Ppt, FileType::Pptx);

        let pdf = convert_bytes(&pptx, FileType::Pptx, FileType::Pdf);

        assert!(pdf.starts_with(b"%PDF-"));
    }
}

mod lok_profile {
    use std::path::Path;

    use crate::process::convert::lok_user_installation;

    #[test]
    fn each_conversion_gets_a_profile_inside_its_job_folder() {
        assert_eq!(
            lok_user_installation(Path::new("/srv/jobs/0193")).unwrap(),
            "file:///srv/jobs/0193/lok-profile"
        );
    }

    #[test]
    fn the_profile_url_escapes_the_folder_path() {
        assert_eq!(
            lok_user_installation(Path::new("/srv/job folder#1")).unwrap(),
            "file:///srv/job%20folder%231/lok-profile"
        );
    }

    #[test]
    fn a_relative_job_folder_is_rejected() {
        assert!(lok_user_installation(Path::new("./0193")).is_err());
    }
}

#[cfg(target_os = "linux")]
mod wait_sites {
    use nix::unistd::Pid;

    use crate::process::wait_sites::describe;

    #[test]
    fn names_each_thread_with_its_wait_channel() {
        let thread = std::fs::read_to_string("/proc/thread-self/comm").unwrap();

        let sites = describe(Pid::this());

        // This thread is running its read of its own `syscall` file, so it
        // has no wait channel.
        assert!(
            sites.contains(&format!(
                "{} wchan=0 syscall={} x",
                thread.trim(),
                nix::libc::SYS_read
            )),
            "{sites}"
        );
    }

    #[test]
    fn a_reaped_child_is_reported_gone() {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = Pid::from_raw(i32::try_from(child.id()).unwrap());
        child.wait().unwrap();

        assert_eq!(describe(pid), "process gone");
    }
}

mod conversion_table {
    use shared_types::document::FileType;

    use crate::utils::{conversion_timeout, get_lok_filter_from_file_types, resolve_file_type};

    #[test]
    fn legacy_upgrades_are_supported() {
        for (from, to) in [
            (FileType::Doc, FileType::Docx),
            (FileType::Xls, FileType::Xlsx),
            (FileType::Ppt, FileType::Pptx),
        ] {
            assert_eq!(get_lok_filter_from_file_types(&from, &to).unwrap(), "");
            assert_eq!(conversion_timeout(&from, &to).as_secs(), 120);
        }
    }

    #[test]
    fn existing_exports_keep_their_filters() {
        assert_eq!(
            get_lok_filter_from_file_types(&FileType::Docx, &FileType::Pdf).unwrap(),
            "writer_pdf_Export"
        );
        assert_eq!(
            get_lok_filter_from_file_types(&FileType::Xlsx, &FileType::Html).unwrap(),
            "calc_HTML_WebQuery"
        );
        assert_eq!(
            get_lok_filter_from_file_types(&FileType::Pptx, &FileType::Pdf).unwrap(),
            "impress_pdf_Export"
        );
        assert_eq!(
            conversion_timeout(&FileType::Docx, &FileType::Pdf).as_secs(),
            30
        );
    }

    #[test]
    fn unsupported_pairs_are_rejected() {
        for (from, to) in [
            (FileType::Doc, FileType::Pdf),
            (FileType::Ppt, FileType::Docx),
            (FileType::Docx, FileType::Doc),
            (FileType::Xlsm, FileType::Xlsx),
        ] {
            assert!(
                get_lok_filter_from_file_types(&from, &to).is_err(),
                "{from}->{to}"
            );
        }
    }

    #[test]
    fn explicit_types_win_over_key_extensions() {
        assert_eq!(
            resolve_file_type(Some(FileType::Ppt), "owner/doc/12").unwrap(),
            FileType::Ppt
        );
        assert_eq!(
            resolve_file_type(Some(FileType::Doc), "owner/doc/7.docx").unwrap(),
            FileType::Doc
        );
    }

    #[test]
    fn key_extensions_are_used_without_explicit_types() {
        assert_eq!(
            resolve_file_type(None, "owner/doc/converted.pdf").unwrap(),
            FileType::Pdf
        );
        assert_eq!(
            resolve_file_type(None, "macro|a.b@c.com/doc/upgraded.PPTX").unwrap(),
            FileType::Pptx
        );
        assert_eq!(
            resolve_file_type(None, "owner/doc/7.docx").unwrap(),
            FileType::Docx
        );
    }

    #[test]
    fn versioned_keys_need_explicit_types() {
        assert!(resolve_file_type(None, "owner/doc/12").is_err());
        // A dotted owner segment is not an extension.
        assert!(resolve_file_type(None, "macro|first.last@macro.com/doc/12").is_err());
    }
}

mod job_cleanup {
    //! Tests `remove_job_folder` directly: CI builds with `--all-features`,
    //! where `disable_cleanup` turns `cleanup_folder` into a no-op.

    use std::path::Path;

    use crate::utils::remove_job_folder;

    /// Removes a job folder prepared by `setup` and checks the outcome.
    fn check(setup: fn(&Path), expect_ok: bool) {
        let root = tempfile::tempdir().unwrap();
        let job = root.path().join("job");
        setup(&job);

        let result = remove_job_folder(job.to_str().unwrap());

        assert_eq!(result.is_ok(), expect_ok, "{result:?}");
        if expect_ok {
            assert!(!job.exists());
        }
    }

    #[test]
    fn removes_the_job_folder() {
        check(
            |job| {
                std::fs::create_dir(job).unwrap();
                std::fs::write(job.join("IN.docx"), b"input").unwrap();
            },
            true,
        );
    }

    #[test]
    fn a_job_that_failed_before_creating_its_folder_cleans_up() {
        check(|_| {}, true);
    }

    #[test]
    fn other_failures_still_surface() {
        check(|job| std::fs::write(job, b"not a folder").unwrap(), false);
    }
}

mod process_message_span {
    //! Exports `process_message` spans with the error-event-to-status mapping
    //! the service's OTel layer uses, so a span's status here matches what
    //! Datadog counts as a span error.

    use aws_sdk_sqs::types::{Message, MessageAttributeValue, MessageSystemAttributeName};
    use opentelemetry::trace::{Status, TracerProvider as _};
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
    use tracing_subscriber::layer::SubscriberExt as _;

    use crate::process::convert::{CONVERT_MAX_RECEIVES, FailedDocumentStore, process_message};

    struct NoopFailedDocuments;

    impl FailedDocumentStore for NoopFailedDocuments {
        async fn mark_pending_docx_damaged(&self, _: &str) -> anyhow::Result<bool> {
            panic!("non-conversion failure must not mark a document damaged");
        }
    }

    fn s3() -> s3_client::S3 {
        let config = aws_sdk_s3::Config::builder()
            .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
            .region(aws_sdk_s3::config::Region::new("us-east-1"))
            .build();
        s3_client::S3::new(aws_sdk_s3::Client::from_conf(config))
    }

    fn lambda() -> lambda_client::Lambda {
        let config = aws_sdk_lambda::Config::builder()
            .behavior_version(aws_sdk_lambda::config::BehaviorVersion::latest())
            .region(aws_sdk_lambda::config::Region::new("us-east-1"))
            .build();
        lambda_client::Lambda::new(aws_sdk_lambda::Client::from_conf(config))
    }

    fn worker() -> sqs_worker::SQSWorker {
        let config = aws_sdk_sqs::Config::builder()
            .behavior_version(aws_sdk_sqs::config::BehaviorVersion::latest())
            .region(aws_sdk_sqs::config::Region::new("us-east-1"))
            .build();
        sqs_worker::SQSWorker::new(
            aws_sdk_sqs::Client::from_conf(config),
            "https://sqs.us-east-1.amazonaws.com/0/convert".to_string(),
            1,
            0,
        )
    }

    /// A queue message for `job_id` converting `from_key` to `to_key`.
    fn message(job_id: &str, from_key: &str, to_key: &str) -> Message {
        let body = serde_json::json!({
            "job_id": job_id,
            "from_bucket": "from-bucket",
            "to_bucket": "to-bucket",
            "from_key": from_key,
            "to_key": to_key,
        });
        Message::builder()
            .message_id("message")
            .message_attributes(
                "job_id",
                MessageAttributeValue::builder()
                    .data_type("String")
                    .string_value(job_id)
                    .build()
                    .unwrap(),
            )
            .body(body.to_string())
            .build()
    }

    /// Runs `process_message` and returns its result and exported span.
    async fn run(message: &Message) -> (anyhow::Result<()>, SpanData) {
        let exporter = InMemorySpanExporter::default();
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(exporter.clone())
            .build();
        let layer = tracing_opentelemetry::layer()
            .with_tracer(provider.tracer("test"))
            .with_error_events_to_status(true);
        let result = {
            let _guard =
                tracing::subscriber::set_default(tracing_subscriber::registry().with(layer));
            tracing::callsite::rebuild_interest_cache();
            process_message(&worker(), &s3(), &lambda(), &NoopFailedDocuments, message).await
        };

        let span = exporter
            .get_finished_spans()
            .unwrap()
            .into_iter()
            .find(|span| span.name == "process_message")
            .expect("process_message span");
        (result, span)
    }

    #[tokio::test]
    async fn a_job_that_fails_before_creating_its_folder_errors_the_span_by_its_failure() {
        let job_id = "process-message-span-unsupported";
        let (result, span) = run(&message(job_id, "uploads/notes.txt", "uploads/notes.pdf")).await;

        assert!(result.is_err());
        assert!(!std::path::Path::new(job_id).exists());
        let Status::Error { description } = &span.status else {
            panic!("expected an errored span, got {:?}", span.status);
        };
        assert!(
            description.contains("unsupported conversion"),
            "span error should be the conversion failure: {description}"
        );
        let events: Vec<_> = span.events.iter().map(|event| &*event.name).collect();
        assert!(
            !events.contains(&"unable to cleanup folder"),
            "cleaning up a missing folder must not log an error: {events:?}"
        );
    }

    #[tokio::test]
    async fn last_receive_non_conversion_failure_in_process_message_does_not_mark_damaged() {
        let job_id = "process-message-span-last-receive-unsupported";
        let message = Message::builder()
            .message_id("message")
            .message_attributes(
                "job_id",
                MessageAttributeValue::builder()
                    .data_type("String")
                    .string_value(job_id)
                    .build()
                    .unwrap(),
            )
            .attributes(
                MessageSystemAttributeName::ApproximateReceiveCount,
                CONVERT_MAX_RECEIVES.to_string(),
            )
            .body(
                serde_json::json!({
                    "job_id": job_id,
                    "from_bucket": "from-bucket",
                    "to_bucket": "to-bucket",
                    "from_key": "macro|owner@example.com/doc-unsupported/1.txt",
                    "to_key": "macro|owner@example.com/doc-unsupported/converted.pdf",
                })
                .to_string(),
            )
            .build();

        // `NoopFailedDocuments` panics if called; `convert()` rejects `.txt -> .pdf`
        // as `ConvertError::Other`, so the final receive must not mark damaged.
        let (result, span) = run(&message).await;

        assert!(result.is_err());
        let doc_attr = span
            .attributes
            .iter()
            .find(|kv| kv.key.as_str() == "document_id")
            .map(|kv| kv.value.as_str().into_owned());
        assert_eq!(doc_attr.as_deref(), Some("doc-unsupported"));
    }
}

mod job_updates {
    //! What a finished conversion reports to the job update handler, which
    //! rejects updates for jobs it does not track.

    use serde_json::json;
    use shared_types::convert::ConvertQueueMessage;

    use crate::process::convert::job_update;

    #[test]
    fn a_tracked_docx_conversion_reports_completion() {
        let req: ConvertQueueMessage = serde_json::from_value(json!({
            "job_id": "job-1",
            "from_bucket": "docx-upload",
            "to_bucket": "doc-storage",
            "from_key": "owner/doc/1.docx",
            "to_key": "owner/doc/converted.pdf",
            "notify_job": true,
        }))
        .unwrap();

        let update = serde_json::to_value(job_update("job-1", &req, true)).unwrap();

        assert_eq!(update["jobId"], "job-1");
        assert_eq!(update["status"], "Completed");
        assert_eq!(update["jobType"], "docx_upload");
        assert_eq!(update["data"]["error"], false);
        assert_eq!(update["data"]["data"]["converted"], true);
    }

    #[test]
    fn a_tracked_docx_conversion_reports_failure() {
        let req: ConvertQueueMessage = serde_json::from_value(json!({
            "job_id": "job-1",
            "from_bucket": "docx-upload",
            "to_bucket": "doc-storage",
            "from_key": "owner/doc/1.docx",
            "to_key": "owner/doc/converted.pdf",
            "notify_job": true,
        }))
        .unwrap();

        let update = serde_json::to_value(job_update("job-1", &req, false)).unwrap();

        assert_eq!(update["status"], "Failed");
        assert_eq!(update["data"]["error"], true);
        assert_eq!(update["data"]["message"], "error converting document");
    }

    #[test]
    fn a_conversion_without_a_job_reports_nothing() {
        let req: ConvertQueueMessage = serde_json::from_value(json!({
            "job_id": "minted",
            "from_bucket": "docx-upload",
            "to_bucket": "doc-storage",
            "from_key": "owner/doc/1.docx",
            "to_key": "owner/doc/converted.pdf",
            "notify_job": false,
        }))
        .unwrap();

        assert!(job_update("minted", &req, true).is_none());
        assert!(job_update("minted", &req, false).is_none());
    }

    #[test]
    fn messages_from_older_producers_still_report() {
        let req: ConvertQueueMessage = serde_json::from_value(json!({
            "job_id": "job-1",
            "from_bucket": "docx-upload",
            "to_bucket": "doc-storage",
            "from_key": "owner/doc/1.docx",
            "to_key": "owner/doc/converted.pdf",
        }))
        .unwrap();

        assert!(job_update("job-1", &req, false).is_some());
    }

    #[test]
    fn non_docx_conversions_report_nothing() {
        let req: ConvertQueueMessage = serde_json::from_value(json!({
            "job_id": "job-1",
            "from_bucket": "doc-storage",
            "to_bucket": "doc-storage",
            "from_key": "owner/doc/13664129",
            "to_key": "owner/doc/upgraded.docx",
            "from_file_type": "doc",
            "to_file_type": "docx",
        }))
        .unwrap();

        assert!(job_update("job-1", &req, true).is_none());
    }
}

mod worker_slots {
    //! How the worker loop hands out its conversion slots.

    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use tokio::sync::{Semaphore, oneshot};
    use tokio_util::{sync::CancellationToken, task::TaskTracker};

    use crate::process::runner::{RECEIVE_RETRY_DELAY, fill_slots};

    /// Longer than any wait these tests expect to finish; the clock is paused,
    /// so it costs nothing.
    const LONG: Duration = Duration::from_secs(600);

    /// A received message: one with a receiver finishes when its sender
    /// fires, one without finishes at once.
    type Message = Option<oneshot::Receiver<()>>;

    async fn process(message: Message) {
        if let Some(finish) = message {
            let _ = finish.await;
        }
    }

    async fn keep(_: Message) {
        panic!("only messages received after shutdown are released");
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_message_holds_only_its_own_slot() {
        let slots = Arc::new(Semaphore::new(2));
        let (shutdown, conversions) = (CancellationToken::new(), TaskTracker::new());
        let asked = Mutex::new(Vec::new());
        let (finish_slow, slow) = oneshot::channel();

        let first = |wanted| {
            asked.lock().unwrap().push(wanted);
            async move { anyhow::Ok(vec![Some(slow), None]) }
        };
        let started = fill_slots(&slots, &shutdown, &conversions, first, process, keep);
        tokio::time::timeout(LONG, started)
            .await
            .expect("starting the messages should not wait for them to finish");

        // The fast message frees its slot while the slow one still runs, so
        // the next receive goes ahead with that one slot.
        let next = |wanted| {
            asked.lock().unwrap().push(wanted);
            async { anyhow::Ok(Vec::<Message>::new()) }
        };
        let received = fill_slots(&slots, &shutdown, &conversions, next, process, keep);
        tokio::time::timeout(LONG, received)
            .await
            .expect("the next receive should not wait for the slow message");
        assert_eq!(*asked.lock().unwrap(), vec![2, 1]);
        assert_eq!(slots.available_permits(), 1);

        finish_slow.send(()).unwrap();
        let all = tokio::time::timeout(LONG, slots.acquire_many(2)).await;
        assert!(
            all.is_ok(),
            "the slow message's slot frees when it finishes"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_receive_gives_its_slots_back_and_pauses_before_the_next() {
        let slots = Arc::new(Semaphore::new(3));
        let (shutdown, conversions) = (CancellationToken::new(), TaskTracker::new());
        let before = tokio::time::Instant::now();

        let failing = |_| async { Err::<Vec<Message>, _>(anyhow::anyhow!("queue unavailable")) };
        fill_slots(&slots, &shutdown, &conversions, failing, process, keep).await;

        assert_eq!(slots.available_permits(), 3);
        assert!(before.elapsed() >= RECEIVE_RETRY_DELAY);
    }

    #[tokio::test(start_paused = true)]
    async fn after_shutdown_nothing_more_is_received() {
        let slots = Arc::new(Semaphore::new(2));
        let (shutdown, conversions) = (CancellationToken::new(), TaskTracker::new());
        let asked = Mutex::new(Vec::new());
        shutdown.cancel();

        let receive = |wanted| {
            asked.lock().unwrap().push(wanted);
            async { anyhow::Ok(Vec::<Message>::new()) }
        };
        fill_slots(&slots, &shutdown, &conversions, receive, process, keep).await;

        assert!(asked.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_stops_waiting_for_a_slot_and_running_conversions_finish() {
        let slots = Arc::new(Semaphore::new(1));
        let (shutdown, conversions) = (CancellationToken::new(), TaskTracker::new());
        let (finish_slow, slow) = oneshot::channel();

        let first = |_| async move { anyhow::Ok(vec![Some(slow)]) };
        fill_slots(&slots, &shutdown, &conversions, first, process, keep).await;

        // Every slot is taken, so the next round waits for one until shutdown.
        let unexpected = |_| async { anyhow::Ok(Vec::<Message>::new()) };
        let waiting = fill_slots(&slots, &shutdown, &conversions, unexpected, process, keep);
        tokio::pin!(waiting);
        assert!(futures::poll!(&mut waiting).is_pending());
        shutdown.cancel();
        tokio::time::timeout(LONG, waiting)
            .await
            .expect("shutdown should end the wait for a slot");

        conversions.close();
        let drained = tokio::time::timeout(LONG, conversions.wait()).await;
        assert!(
            drained.is_err(),
            "the running conversion is still waited for"
        );

        finish_slow.send(()).unwrap();
        let drained = tokio::time::timeout(LONG, conversions.wait()).await;
        assert!(
            drained.is_ok(),
            "the drain ends when the conversion finishes"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn messages_received_after_shutdown_go_back_to_the_queue() {
        let slots = Arc::new(Semaphore::new(2));
        let (shutdown, conversions) = (CancellationToken::new(), TaskTracker::new());
        let released = Mutex::new(0);

        // The stop lands while the receive is out, before its messages return.
        let receive = |_| {
            shutdown.cancel();
            async { anyhow::Ok(vec![None, None]) }
        };
        let release = |_: Message| {
            *released.lock().unwrap() += 1;
            async {}
        };
        fill_slots(&slots, &shutdown, &conversions, receive, process, release).await;

        assert_eq!(*released.lock().unwrap(), 2);
        assert!(conversions.is_empty());
        assert_eq!(slots.available_permits(), 2);
    }
}

mod failed_conversion_marking {
    //! Marking a pending Word document `failed`/`damaged` on its final SQS
    //! conversion failure, and keeping every guard intact.

    use std::sync::{Arc, Mutex};

    use aws_sdk_sqs::types::{Message, MessageAttributeValue, MessageSystemAttributeName};
    use model_owner::Owner;
    use nix::sys::signal::Signal;
    use nix::sys::wait::WaitStatus;
    use nix::unistd::Pid;
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
    use s3_key::{
        UpgradedOfficeFormat, build_cloud_storage_bucket_document_key,
        build_docx_staging_bucket_document_key, build_docx_staging_bucket_upgraded_key,
        build_docx_to_pdf_converted_document_key, build_temp_docx_key,
        build_upgraded_office_document_key,
    };
    use serde_json::json;
    use shared_types::convert::ConvertQueueMessage;
    use shared_types::document::FileType;
    use sqlx::{Pool, Postgres};
    use tracing_subscriber::layer::SubscriberExt as _;

    use crate::process::convert::{
        CONVERT_MAX_RECEIVES, ConvertError, EXIT_CONVERSION_FAILED, EXIT_LOK_INIT_FAILED,
        EXIT_LOW_DISK_SPACE, FailedDocumentStore, MIN_FREE_DISK_BYTES_FOR_DAMAGED,
        available_disk_bytes, classify_child_status, conversion_failure_exit_code,
        has_sufficient_disk_space, is_last_receive, process_message_with, run_lok_conversion,
        word_document_id_for_failure,
    };

    fn worker() -> sqs_worker::SQSWorker {
        let config = aws_sdk_sqs::Config::builder()
            .behavior_version(aws_sdk_sqs::config::BehaviorVersion::latest())
            .region(aws_sdk_sqs::config::Region::new("us-east-1"))
            .build();
        sqs_worker::SQSWorker::new(
            aws_sdk_sqs::Client::from_conf(config),
            "https://sqs.us-east-1.amazonaws.com/0/convert".to_string(),
            1,
            0,
        )
    }

    fn sqs_message(req: &ConvertQueueMessage, receive_count: Option<u32>) -> Message {
        let mut builder = Message::builder()
            .message_id("msg-1")
            .message_attributes(
                "job_id",
                MessageAttributeValue::builder()
                    .data_type("String")
                    .string_value(&req.job_id)
                    .build()
                    .unwrap(),
            )
            .body(serde_json::to_string(req).unwrap());
        if let Some(count) = receive_count {
            builder = builder.attributes(
                MessageSystemAttributeName::ApproximateReceiveCount,
                count.to_string(),
            );
        }
        builder.build()
    }

    fn convert_msg(
        from_key: String,
        to_key: String,
        from_file_type: Option<FileType>,
        to_file_type: Option<FileType>,
        notify_job: bool,
    ) -> ConvertQueueMessage {
        ConvertQueueMessage {
            job_id: "job-7461-test".to_string(),
            from_bucket: "from-bucket".to_string(),
            to_bucket: "to-bucket".to_string(),
            from_key,
            to_key,
            from_file_type,
            to_file_type,
            notify_job,
        }
    }

    #[derive(Clone)]
    struct RecordingStore {
        events: Arc<Mutex<Vec<String>>>,
        outcome: Result<bool, String>,
    }

    impl RecordingStore {
        fn returning(outcome: Result<bool, &str>) -> Self {
            Self {
                events: Arc::new(Mutex::new(Vec::new())),
                outcome: outcome.map_err(str::to_owned),
            }
        }
    }

    impl FailedDocumentStore for RecordingStore {
        async fn mark_pending_docx_damaged(&self, document_id: &str) -> anyhow::Result<bool> {
            self.events
                .lock()
                .unwrap()
                .push(format!("mark:{document_id}"));
            match &self.outcome {
                Ok(marked) => Ok(*marked),
                Err(message) => anyhow::bail!("{message}"),
            }
        }
    }

    async fn run_with_span(
        store: &impl FailedDocumentStore,
        message: &Message,
        conversion: impl FnOnce() -> Result<(), ConvertError>,
        events: Arc<Mutex<Vec<String>>>,
    ) -> (anyhow::Result<()>, SpanData) {
        let exporter = InMemorySpanExporter::default();
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(exporter.clone())
            .build();
        let layer = tracing_opentelemetry::layer()
            .with_tracer(provider.tracer("test"))
            .with_error_events_to_status(true);

        let result = {
            let _guard =
                tracing::subscriber::set_default(tracing_subscriber::registry().with(layer));
            tracing::callsite::rebuild_interest_cache();
            process_message_with(
                &worker(),
                store,
                message,
                async |_, _| conversion(),
                async |update| {
                    let status = update.status.into_owned();
                    events.lock().unwrap().push(format!("job_update:{status}"));
                    Ok(())
                },
            )
            .await
        };

        let span = exporter
            .get_finished_spans()
            .unwrap()
            .into_iter()
            .find(|span| span.name == "process_message")
            .expect("process_message span");
        (result, span)
    }

    fn span_attr(span: &SpanData, key: &str) -> Option<String> {
        span.attributes
            .iter()
            .find(|kv| kv.key.as_str() == key)
            .map(|kv| kv.value.as_str().into_owned())
    }

    #[test]
    fn word_document_id_matches_every_docx_pipeline_key_shape() {
        let doc_id = "33333333-3333-7333-8333-333333333333";
        let owners = [
            Owner::from_principal_str("macro|owner@example.com").unwrap(),
            Owner::from_principal_str("bot|11111111-1111-1111-1111-111111111111").unwrap(),
            Owner::from_principal_str("22222222-2222-2222-2222-222222222222").unwrap(),
        ];

        for owner in &owners {
            // 1. Normal .docx upload -> converted.pdf
            let upload = convert_msg(
                build_docx_staging_bucket_document_key(owner, doc_id, 42),
                build_docx_to_pdf_converted_document_key(owner, doc_id),
                None,
                None,
                true,
            );
            assert_eq!(
                word_document_id_for_failure(&upload).as_deref(),
                Some(doc_id)
            );

            // 2. Backfill temp_files/{id}.docx -> converted.pdf
            let backfill = convert_msg(
                build_temp_docx_key(doc_id),
                build_docx_to_pdf_converted_document_key(owner, doc_id),
                None,
                None,
                false,
            );
            assert_eq!(
                word_document_id_for_failure(&backfill).as_deref(),
                Some(doc_id)
            );

            // 3. Renamed .doc uploaded as .docx -> upgraded staging key (with and without trace id)
            for trace_id in [Some("4bf92f3577b34da6a3ce929d0e0e4736"), None] {
                let upgraded_key =
                    build_docx_staging_bucket_upgraded_key(owner, doc_id, 42, trace_id);
                let upgrade = convert_msg(
                    build_docx_staging_bucket_document_key(owner, doc_id, 42),
                    upgraded_key.clone(),
                    Some(FileType::Doc),
                    Some(FileType::Docx),
                    false,
                );
                assert_eq!(
                    word_document_id_for_failure(&upgrade).as_deref(),
                    Some(doc_id)
                );

                // 4. Second pass after renamed .doc upgrade -> converted.pdf
                let pass2 = convert_msg(
                    upgraded_key,
                    build_docx_to_pdf_converted_document_key(owner, doc_id),
                    None,
                    None,
                    true,
                );
                assert_eq!(
                    word_document_id_for_failure(&pass2).as_deref(),
                    Some(doc_id)
                );
            }
        }
    }

    #[test]
    fn legacy_office_upgrades_and_unrelated_keys_are_excluded() {
        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let doc_id = "33333333-3333-7333-8333-333333333333";

        for (from, to, format) in [
            (FileType::Doc, FileType::Docx, UpgradedOfficeFormat::Docx),
            (FileType::Xls, FileType::Xlsx, UpgradedOfficeFormat::Xlsx),
            (FileType::Ppt, FileType::Pptx, UpgradedOfficeFormat::Pptx),
        ] {
            let legacy = convert_msg(
                build_cloud_storage_bucket_document_key(&owner, doc_id, 7),
                build_upgraded_office_document_key(&owner, doc_id, format),
                Some(from),
                Some(to),
                false,
            );
            assert_eq!(word_document_id_for_failure(&legacy), None);
        }

        for bad_to_key in [
            "uploads/notes.pdf",
            "//converted.pdf",
            "macro|owner@example.com//converted.pdf",
            "/doc-1/converted.pdf",
            "macro|owner@example.com/doc-1/not-a-bom.upgraded.docx",
            "macro|owner@example.com/doc-1/42.upgraded..docx",
            "macro|owner@example.com/doc-1/42.upgraded.pdf",
            "macro|owner@example.com/doc-1/42.upgraded.a.b.docx",
            "macro|owner@example.com/doc-1/42.docx",
        ] {
            let req: ConvertQueueMessage = serde_json::from_value(json!({
                "job_id": "job-1",
                "from_bucket": "b",
                "to_bucket": "b",
                "from_key": "macro|owner@example.com/doc-1/42.docx",
                "to_key": bad_to_key,
            }))
            .unwrap();
            assert_eq!(
                word_document_id_for_failure(&req),
                None,
                "unexpected match for {bad_to_key}"
            );
        }
    }

    #[test]
    fn receive_count_marks_only_at_or_above_queue_max_receives() {
        assert!(!is_last_receive(None));
        assert!(!is_last_receive(Some(0)));
        assert!(!is_last_receive(Some(1)));
        assert!(is_last_receive(Some(CONVERT_MAX_RECEIVES)));
        assert!(is_last_receive(Some(CONVERT_MAX_RECEIVES + 1)));
    }

    #[test]
    fn child_exit_classification_separates_conversion_failures_from_host_errors() {
        let pid = Pid::from_raw(1234);

        assert!(
            classify_child_status("job", pid, WaitStatus::Exited(pid, 0), false, true, false)
                .is_ok()
        );
        assert!(
            classify_child_status("job", pid, WaitStatus::Exited(pid, 0), true, true, true).is_ok()
        );

        // Document-caused conversion failures (after LOK initialized, with disk free).
        let conv = classify_child_status(
            "job",
            pid,
            WaitStatus::Exited(pid, EXIT_CONVERSION_FAILED),
            false,
            true,
            false,
        )
        .unwrap_err();
        assert!(conv.is_conversion_failure());

        for crash_signal in [Signal::SIGSEGV, Signal::SIGABRT] {
            let crash = classify_child_status(
                "job",
                pid,
                WaitStatus::Signaled(pid, crash_signal, false),
                false,
                true,
                false,
            )
            .unwrap_err();
            assert!(crash.is_conversion_failure(), "{crash_signal:?}");
        }

        // Post-init conversion timeout is `Other` so valid slow/large files stay pending.
        let timed_out = classify_child_status(
            "job",
            pid,
            WaitStatus::Signaled(pid, Signal::SIGKILL, false),
            true,
            true,
            false,
        )
        .unwrap_err();
        assert!(!timed_out.is_conversion_failure());

        // Host / LOK-init / stop / OOM / full-disk failures must not mark documents damaged.
        for timed_out in [false, true] {
            let lok_init = classify_child_status(
                "job",
                pid,
                WaitStatus::Exited(pid, EXIT_LOK_INIT_FAILED),
                timed_out,
                false,
                false,
            )
            .unwrap_err();
            assert!(!lok_init.is_conversion_failure());

            for stop_signal in [Signal::SIGTERM, Signal::SIGINT] {
                let stopped = classify_child_status(
                    "job",
                    pid,
                    WaitStatus::Signaled(pid, stop_signal, false),
                    timed_out,
                    true,
                    false,
                )
                .unwrap_err();
                assert!(!stopped.is_conversion_failure());
            }
        }

        // Untimed-out SIGKILL (e.g., cgroup OOM killer) is a host error.
        let oom = classify_child_status(
            "job",
            pid,
            WaitStatus::Signaled(pid, Signal::SIGKILL, false),
            false,
            true,
            false,
        )
        .unwrap_err();
        assert!(!oom.is_conversion_failure());

        // Crash or timeout during Office::new (before lok-ready marker exists).
        let init_crash = classify_child_status(
            "job",
            pid,
            WaitStatus::Signaled(pid, Signal::SIGABRT, false),
            false,
            false,
            false,
        )
        .unwrap_err();
        assert!(!init_crash.is_conversion_failure());

        let init_timeout = classify_child_status(
            "job",
            pid,
            WaitStatus::Signaled(pid, Signal::SIGKILL, false),
            true,
            false,
            false,
        )
        .unwrap_err();
        assert!(!init_timeout.is_conversion_failure());

        // Child-side disk-exhaustion or statvfs-failure evidence
        // (`EXIT_LOW_DISK_SPACE`) must stay `Other` even when the parent's
        // later `statvfs` sees recovered space.
        assert!(!has_sufficient_disk_space(None));
        assert!(!has_sufficient_disk_space(Some(0)));
        assert!(!has_sufficient_disk_space(Some(
            MIN_FREE_DISK_BYTES_FOR_DAMAGED - 1
        )));
        assert!(has_sufficient_disk_space(Some(
            MIN_FREE_DISK_BYTES_FOR_DAMAGED
        )));
        assert_eq!(conversion_failure_exit_code(Some(0)), EXIT_LOW_DISK_SPACE);
        assert_eq!(
            conversion_failure_exit_code(Some(MIN_FREE_DISK_BYTES_FOR_DAMAGED - 1)),
            EXIT_LOW_DISK_SPACE
        );
        assert_eq!(
            conversion_failure_exit_code(Some(MIN_FREE_DISK_BYTES_FOR_DAMAGED)),
            EXIT_CONVERSION_FAILED
        );
        assert_eq!(conversion_failure_exit_code(None), EXIT_LOW_DISK_SPACE);

        for timed_out in [false, true] {
            let child_low_disk = classify_child_status(
                "job",
                pid,
                WaitStatus::Exited(pid, EXIT_LOW_DISK_SPACE),
                timed_out,
                true,
                false,
            )
            .unwrap_err();
            assert!(!child_low_disk.is_conversion_failure());
        }

        // Supplemental parent-side full-disk check still protects crashes.
        let full_disk_exit = classify_child_status(
            "job",
            pid,
            WaitStatus::Exited(pid, EXIT_CONVERSION_FAILED),
            false,
            true,
            true,
        )
        .unwrap_err();
        assert!(!full_disk_exit.is_conversion_failure());

        let full_disk_timeout = classify_child_status(
            "job",
            pid,
            WaitStatus::Signaled(pid, Signal::SIGKILL, false),
            true,
            true,
            true,
        )
        .unwrap_err();
        assert!(!full_disk_timeout.is_conversion_failure());

        let dir = tempfile::tempdir().unwrap();
        assert!(
            available_disk_bytes(dir.path()).is_some_and(|free| free > 0),
            "statvfs should report available bytes on an existing job folder"
        );
        let missing = dir.path().join("missing-job-folder");
        assert_eq!(available_disk_bytes(&missing), None);
        assert!(!has_sufficient_disk_space(available_disk_bytes(&missing)));
    }

    #[tokio::test]
    async fn nonexistent_lok_path_classifies_as_host_error_through_real_fork() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("IN.docx");
        let output = dir.path().join("OUT.pdf");
        std::fs::write(&input, b"not a real docx").unwrap();

        let err = run_lok_conversion(
            "lok-init-test",
            "/nonexistent/libreoffice/program",
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            "pdf",
            "writer_pdf_Export",
            std::time::Duration::from_secs(10),
        )
        .await
        .unwrap_err();

        assert!(
            !err.is_conversion_failure(),
            "missing LOK install must classify as ConvertError::Other, got {err:?}"
        );
    }

    #[tokio::test]
    async fn first_receive_and_missing_receive_count_do_not_mark_damaged() {
        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "doc-retry", 1),
            build_docx_to_pdf_converted_document_key(&owner, "doc-retry"),
            None,
            None,
            false,
        );

        for receive_count in [Some(1), None] {
            let store = RecordingStore::returning(Ok(true));
            let msg = sqs_message(&req, receive_count);
            let (result, span) = run_with_span(
                &store,
                &msg,
                || {
                    Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                        "conversion failed"
                    )))
                },
                store.events.clone(),
            )
            .await;

            assert!(result.is_err());
            assert!(store.events.lock().unwrap().is_empty());
            assert_eq!(
                span_attr(&span, "document_id").as_deref(),
                Some("doc-retry")
            );
            assert_eq!(span_attr(&span, "marked_damaged"), None);
        }
    }

    #[tokio::test]
    async fn last_receive_conversion_failure_marks_damaged_before_job_update() {
        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "doc-broken", 9),
            build_docx_to_pdf_converted_document_key(&owner, "doc-broken"),
            None,
            None,
            true,
        );
        let store = RecordingStore::returning(Ok(true));
        let msg = sqs_message(&req, Some(CONVERT_MAX_RECEIVES));

        let (result, span) = run_with_span(
            &store,
            &msg,
            || {
                Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                    "conversion failed"
                )))
            },
            store.events.clone(),
        )
        .await;

        assert!(
            result.is_err(),
            "last receive still returns Err for DLQ redrive"
        );
        assert_eq!(
            *store.events.lock().unwrap(),
            vec!["mark:doc-broken", "job_update:Failed"]
        );
        assert_eq!(
            span_attr(&span, "document_id").as_deref(),
            Some("doc-broken")
        );
        assert_eq!(span_attr(&span, "marked_damaged").as_deref(), Some("true"));
    }

    #[tokio::test]
    async fn last_receive_renamed_doc_upgrade_and_backfill_failures_mark_damaged() {
        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let cases = [
            (
                "doc-renamed",
                convert_msg(
                    build_docx_staging_bucket_document_key(&owner, "doc-renamed", 4),
                    build_docx_staging_bucket_upgraded_key(
                        &owner,
                        "doc-renamed",
                        4,
                        Some("4bf92f3577b34da6a3ce929d0e0e4736"),
                    ),
                    Some(FileType::Doc),
                    Some(FileType::Docx),
                    false,
                ),
            ),
            (
                "doc-backfill",
                convert_msg(
                    build_temp_docx_key("doc-backfill"),
                    build_docx_to_pdf_converted_document_key(&owner, "doc-backfill"),
                    None,
                    None,
                    false,
                ),
            ),
        ];

        for (expected_id, req) in cases {
            let store = RecordingStore::returning(Ok(true));
            let msg = sqs_message(&req, Some(CONVERT_MAX_RECEIVES));
            let (result, _) = run_with_span(
                &store,
                &msg,
                || {
                    Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                        "conversion failed"
                    )))
                },
                store.events.clone(),
            )
            .await;

            assert!(result.is_err());
            assert_eq!(
                *store.events.lock().unwrap(),
                vec![format!("mark:{expected_id}")]
            );
        }
    }

    #[tokio::test]
    async fn last_receive_infrastructure_and_legacy_doc_failures_do_not_mark_damaged() {
        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let docx_req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "doc-s3-err", 3),
            build_docx_to_pdf_converted_document_key(&owner, "doc-s3-err"),
            None,
            None,
            false,
        );
        let store = RecordingStore::returning(Ok(true));
        let (result, _) = run_with_span(
            &store,
            &sqs_message(&docx_req, Some(CONVERT_MAX_RECEIVES)),
            || {
                Err(ConvertError::Other(anyhow::anyhow!(
                    "unable to get object from S3"
                )))
            },
            store.events.clone(),
        )
        .await;
        assert!(result.is_err());
        assert!(store.events.lock().unwrap().is_empty());

        // A post-init timeout on the final receive classifies as `Other` and
        // must leave the pending document untouched (no DB write).
        let timeout_req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "doc-timeout", 4),
            build_docx_to_pdf_converted_document_key(&owner, "doc-timeout"),
            None,
            None,
            false,
        );
        let store = RecordingStore::returning(Ok(true));
        let pid = Pid::from_raw(4321);
        let (result, span) = run_with_span(
            &store,
            &sqs_message(&timeout_req, Some(CONVERT_MAX_RECEIVES)),
            || {
                classify_child_status(
                    "job-timeout",
                    pid,
                    WaitStatus::Signaled(pid, Signal::SIGKILL, false),
                    true,
                    true,
                    false,
                )
            },
            store.events.clone(),
        )
        .await;
        assert!(result.is_err());
        assert!(store.events.lock().unwrap().is_empty());
        assert_eq!(span_attr(&span, "marked_damaged"), None);

        // Child-side disk-exhaustion exit (`EXIT_LOW_DISK_SPACE`) must leave
        // the pending document untouched even if parent `statvfs` later sees
        // recovered space (`low_disk_space = false`).
        let disk_req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "doc-low-disk", 5),
            build_docx_to_pdf_converted_document_key(&owner, "doc-low-disk"),
            None,
            None,
            false,
        );
        let store = RecordingStore::returning(Ok(true));
        let (result, span) = run_with_span(
            &store,
            &sqs_message(&disk_req, Some(CONVERT_MAX_RECEIVES)),
            || {
                classify_child_status(
                    "job-low-disk",
                    pid,
                    WaitStatus::Exited(pid, EXIT_LOW_DISK_SPACE),
                    false,
                    true,
                    false,
                )
            },
            store.events.clone(),
        )
        .await;
        assert!(result.is_err());
        assert!(store.events.lock().unwrap().is_empty());
        assert_eq!(span_attr(&span, "marked_damaged"), None);

        let legacy_req = convert_msg(
            build_cloud_storage_bucket_document_key(&owner, "doc-legacy", 3),
            build_upgraded_office_document_key(&owner, "doc-legacy", UpgradedOfficeFormat::Docx),
            Some(FileType::Doc),
            Some(FileType::Docx),
            false,
        );
        let store = RecordingStore::returning(Ok(true));
        let (result, _) = run_with_span(
            &store,
            &sqs_message(&legacy_req, Some(CONVERT_MAX_RECEIVES)),
            || {
                Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                    "conversion failed"
                )))
            },
            store.events.clone(),
        )
        .await;
        assert!(result.is_err());
        assert!(store.events.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_db_error_while_marking_damaged_still_sends_job_update_and_returns_conversion_error()
    {
        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "doc-db-err", 5),
            build_docx_to_pdf_converted_document_key(&owner, "doc-db-err"),
            None,
            None,
            true,
        );
        let store = RecordingStore::returning(Err("connection refused"));
        let msg = sqs_message(&req, Some(CONVERT_MAX_RECEIVES));

        let (result, _) = run_with_span(
            &store,
            &msg,
            || {
                Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                    "conversion failed"
                )))
            },
            store.events.clone(),
        )
        .await;

        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("conversion failed")
        );
        assert_eq!(
            *store.events.lock().unwrap(),
            vec!["mark:doc-db-err", "job_update:Failed"]
        );
    }

    #[tokio::test]
    async fn send_job_update_error_still_marks_pending_docx_damaged_first() {
        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "doc-ws-err", 6),
            build_docx_to_pdf_converted_document_key(&owner, "doc-ws-err"),
            None,
            None,
            true,
        );
        let store = RecordingStore::returning(Ok(true));
        let msg = sqs_message(&req, Some(CONVERT_MAX_RECEIVES));

        let exporter = InMemorySpanExporter::default();
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(exporter.clone())
            .build();
        let layer = tracing_opentelemetry::layer()
            .with_tracer(provider.tracer("test"))
            .with_error_events_to_status(true);

        let result = {
            let _guard =
                tracing::subscriber::set_default(tracing_subscriber::registry().with(layer));
            tracing::callsite::rebuild_interest_cache();
            process_message_with(
                &worker(),
                &store,
                &msg,
                async |_, _| {
                    Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                        "conversion failed"
                    )))
                },
                async |_| Err(anyhow::anyhow!("lambda unavailable")),
            )
            .await
        };

        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("lambda unavailable")
        );
        assert_eq!(*store.events.lock().unwrap(), vec!["mark:doc-ws-err"]);
        let span = exporter
            .get_finished_spans()
            .unwrap()
            .into_iter()
            .find(|span| span.name == "process_message")
            .expect("process_message span");
        assert_eq!(span_attr(&span, "marked_damaged").as_deref(), Some("true"));
    }

    #[tokio::test]
    async fn already_transitioned_document_records_marked_damaged_false_without_error_event() {
        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "doc-already-ready", 7),
            build_docx_to_pdf_converted_document_key(&owner, "doc-already-ready"),
            None,
            None,
            false,
        );
        let store = RecordingStore::returning(Ok(false));
        let msg = sqs_message(&req, Some(CONVERT_MAX_RECEIVES));

        let (result, span) = run_with_span(
            &store,
            &msg,
            || {
                Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                    "conversion failed"
                )))
            },
            store.events.clone(),
        )
        .await;

        assert!(result.is_err());
        assert_eq!(
            *store.events.lock().unwrap(),
            vec!["mark:doc-already-ready"]
        );
        assert_eq!(
            span_attr(&span, "document_id").as_deref(),
            Some("doc-already-ready")
        );
        assert_eq!(span_attr(&span, "marked_damaged").as_deref(), Some("false"));
        let events: Vec<_> = span.events.iter().map(|e| &*e.name).collect();
        assert!(
            !events.contains(&"unable to mark failed Word document damaged"),
            "unexpected DB error event: {events:?}"
        );
    }

    #[sqlx::test(
        migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
        fixtures(path = "../../fixtures", scripts("docx_files"))
    )]
    async fn process_message_transitions_pending_docx_in_postgres_only_on_last_receive(
        pool: Pool<Postgres>,
    ) -> anyhow::Result<()> {
        sqlx::query!(
            r#"
            UPDATE "Document"
            SET "contentState" = 'pending',
                "contentLocation" = 'converted_pdf',
                "contentFailure" = NULL,
                "uploaded" = true
            WHERE id = 'docx-a'
            "#
        )
        .execute(&pool)
        .await?;

        let owner = Owner::from_principal_str("macro|owner@example.com").unwrap();
        let req = convert_msg(
            build_docx_staging_bucket_document_key(&owner, "docx-a", 2),
            build_docx_to_pdf_converted_document_key(&owner, "docx-a"),
            None,
            None,
            false,
        );

        let first = process_message_with(
            &worker(),
            &pool,
            &sqs_message(&req, Some(1)),
            async |_, _| {
                Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                    "conversion failed"
                )))
            },
            async |_| Ok(()),
        )
        .await;
        assert!(first.is_err());

        let after_first = sqlx::query!(
            r#"SELECT "contentState", "contentFailure" FROM "Document" WHERE id = 'docx-a'"#
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(after_first.contentState, "pending");
        assert_eq!(after_first.contentFailure, None);

        let second = process_message_with(
            &worker(),
            &pool,
            &sqs_message(&req, Some(CONVERT_MAX_RECEIVES)),
            async |_, _| {
                Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                    "conversion failed"
                )))
            },
            async |_| Ok(()),
        )
        .await;
        assert!(second.is_err());

        let after_second = sqlx::query!(
            r#"SELECT "uploaded", "contentState", "contentLocation", "contentFailure" FROM "Document" WHERE id = 'docx-a'"#
        )
        .fetch_one(&pool)
        .await?;
        assert!(!after_second.uploaded);
        assert_eq!(after_second.contentState, "failed");
        assert_eq!(after_second.contentLocation, None);
        assert_eq!(after_second.contentFailure.as_deref(), Some("damaged"));
        Ok(())
    }
}
