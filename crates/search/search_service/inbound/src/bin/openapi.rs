#![allow(unused)]

use search_service_inbound::api::swagger::ApiDoc as SearchApiDoc;
use utoipa::OpenApi;

fn main() {
    println!("{}", SearchApiDoc::openapi().to_pretty_json().unwrap());
}
