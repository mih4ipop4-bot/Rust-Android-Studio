use std::path::Path;
use std::sync::OnceLock;

use syntect::parsing::{SyntaxReference, SyntaxSet};

fn syntax_set() -> &'static SyntaxSet {
    static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

/// Returns the Syntect syntax name for a file path, when recognized.
pub fn syntax_name_for_path(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?;
    let syntax: &SyntaxReference = syntax_set().find_syntax_by_extension(extension)?;
    Some(syntax.name.clone())
}
