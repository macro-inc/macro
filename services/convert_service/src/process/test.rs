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

        assert!(result.is_err(), "a damaged {} converted", from.as_str());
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

    use aws_sdk_sqs::types::{Message, MessageAttributeValue};
    use opentelemetry::trace::{Status, TracerProvider as _};
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
    use tracing_subscriber::layer::SubscriberExt as _;

    use crate::process::convert::process_message;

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
            process_message(&worker(), &s3(), &lambda(), message).await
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
