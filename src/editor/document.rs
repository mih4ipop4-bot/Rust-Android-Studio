use ropey::Rope;

/// Text document backed by Ropey for efficient edits in larger files.
#[derive(Debug, Clone)]
pub struct Document {
    text: Rope,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Self {
            text: Rope::new(),
        }
    }

    pub fn from_text(text: &str) -> Self {
        Self {
            text: Rope::from_str(text),
        }
    }

    pub fn to_string(&self) -> String {
        self.text.to_string()
    }

    pub fn len_chars(&self) -> usize {
        self.text.len_chars()
    }

    pub fn is_empty(&self) -> bool {
        self.text.len_chars() == 0
    }
}
