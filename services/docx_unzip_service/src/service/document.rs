mod bom_parts;
mod notify_docx_upload_job;
mod process_document;
mod read_upload;
mod unzip;

pub use bom_parts::upload_bom_parts;
pub use notify_docx_upload_job::handle_docx_unzip_failure;
pub use process_document::process;
pub use read_upload::{Route, read_upload, route};
pub use unzip::unzip;
#[cfg(test)]
/// Used in testing to load a file into bytes
pub(in crate::service::document) fn load_file_into_vec(filename: &str) -> std::io::Result<Vec<u8>> {
    std::fs::read(filename)
}
