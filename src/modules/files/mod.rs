//! Shared project filesystem service and safety policies.
//! Service filesystem dùng chung cho project và các policy bảo vệ đường dẫn.

pub mod checksum;
pub mod error;
pub mod excerpt;
pub mod model;
pub mod path_policy;
pub mod service;
