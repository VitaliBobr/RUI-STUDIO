use std::{ops::Range, sync::Arc};
use studio_core::completion::{self, Highlight};
#[derive(Default)]
pub(super) struct Syntax {
    source: Option<Arc<str>>,
    range: Range<usize>,
    spans: Vec<(Range<usize>, Highlight)>,
}
impl Syntax {
    pub(super) fn spans(
        &mut self,
        _: &egui::Context,
        source: &Arc<str>,
        range: Range<usize>,
        rust: bool,
    ) -> &[(Range<usize>, Highlight)] {
        if self.range != range
            || self
                .source
                .as_ref()
                .is_none_or(|old| !Arc::ptr_eq(old, source))
        {
            self.spans =
                completion::highlights(source.get(range.clone()).unwrap_or_default(), rust)
                    .collect();
            self.range = range;
            self.source = Some(source.clone());
        }
        &self.spans
    }
}
