//! Parameter subsystem (SPEC 2.6, ROADMAP Aşama 5).
//!
//! Protocol engine, `.param` file parser/writer, XML metadata, and failsafe pre-arm verification.

pub mod alias;
pub mod file;
pub mod metadata;
pub mod protocol;

pub use alias::resolve;

pub use file::{
    ParamDiff, ParamFileError, cache_path, diff_params, format_param_file, load_cache,
    parse_param_file, save_cache,
};
pub use metadata::{MetadataError, ParamMetadata, embedded_pdef_xml, metadata, parse_pdef_xml};
pub use protocol::{
    FailsafeIssue, FailsafeSeverity, PROTECTED_PREFIXES, ParamChangeSource, ParamClient,
    ParamEngine, ParamError, ParamEvent, ParamPullInfo, ParamPullMethod, ParamPullStatus,
    ParamValue, failsafe_issues, floats_equal, is_protected, param_id_to_str, str_to_param_id,
};
