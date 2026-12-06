//! Runtime configuration for document URL signing.

use documents_core::models::DocumentUrlSigningMode;

/// Reads the existing local-AWS configuration for every URL request.
pub struct CloudFrontSigningMode;

impl DocumentUrlSigningMode for CloudFrontSigningMode {
    fn should_sign_urls(&self) -> bool {
        !macro_aws_config::is_local_aws()
    }
}
