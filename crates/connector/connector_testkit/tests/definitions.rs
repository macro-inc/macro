//! The definitions suite ([`connector_testkit::suites::definitions`]) in
//! process. The catalog's own check is `connector_defs/tests/catalog.rs`.

use connector_testkit::world::InProcess;

connector_testkit::definitions_suite!(InProcess);
