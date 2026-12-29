//! Page templates for every route on `getinkling.dev`.

mod cloud;
mod docs;
mod landing;
mod product;

pub use cloud::{cloud_page, pricing_page, security_page};
pub use docs::{about_page, credits_page, legal_doc_page, legal_index_page, not_found_page};
pub use landing::home_page;
pub use product::{changelog_index_page, changelog_version_page, download_page, features_page};
