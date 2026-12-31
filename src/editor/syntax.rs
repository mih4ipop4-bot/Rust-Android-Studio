use std::path::Path;
use std::sync::OnceLock;

use egui::{Color32, FontId, TextFormat, text::LayoutJob};
use syntect::highlighting::{Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::easy::HighlightLines;
use syntect::util::LinesWithEndings;

fn syntax_set() -> &'static SyntaxSet {
    static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
    SYNTAX_SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn editor_theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| {
        ThemeSet::load_defaults().themes["base16-ocean.dark"].clone()
    })
}

/// Returns the Syntect syntax name for a file path, when recognized.
pub fn syntax_name_for_path(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?;
    let syntax: &SyntaxReference = syntax_set().find_syntax_by_extension(extension)?;
    Some(syntax.name.clone())
}

/// Builds an egui layout job with Syntect token colors for the active file type.
pub fn highlighted_layout(text: &str, extension: Option<&str>, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;

    let Some(syntax) = extension.and_then(|ext| syntax_set().find_syntax_by_extension(ext)) else {
        job.append(
            text,
            0.0,
            TextFormat::simple(FontId::monospace(14.0), Color32::from_rgb(205, 214, 224)),
        );
        return job;
    };

    let mut highlighter = HighlightLines::new(syntax, editor_theme());
    for line in LinesWithEndings::from(text) {
        match highlighter.highlight_line(line, syntax_set()) {
            Ok(regions) => {
                for (style, fragment) in regions {
                    let foreground = style.foreground;
                    job.append(
                        fragment,
                        0.0,
                        TextFormat::simple(
                            FontId::monospace(14.0),
                            Color32::from_rgb(foreground.r, foreground.g, foreground.b),
                        ),
                    );
                }
            }
            Err(_) => job.append(
                line,
                0.0,
                TextFormat::simple(FontId::monospace(14.0), Color32::from_rgb(205, 214, 224)),
            ),
        }
    }
    job
}
