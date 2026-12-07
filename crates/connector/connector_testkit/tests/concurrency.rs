//! The concurrency suite ([`connector_testkit::suites::concurrency`]) in process.
//! The 1,000-seed run is ignored by default: `--ignored` runs it.

use connector_testkit::world::InProcess;

connector_testkit::concurrency_suite!(InProcess);
