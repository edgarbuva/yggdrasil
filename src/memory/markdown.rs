use pulldown_cmark::{Event, Options, Parser, Tag};

#[derive(Debug)]
pub(super) struct Fragment<'a> {
    pub section: String,
    pub start: usize,
    pub text: &'a str,
}

// Only split between top-level Markdown blocks. The parser's byte offsets
// preserve original whitespace, CRLF, tables and fenced code verbatim.
pub(super) fn fragments(source: &str) -> Vec<Fragment<'_>> {
    let mut headings: Vec<(usize, String)> = vec![];
    let mut result = Vec::new();
    let mut depth = 0;
    for (event, range) in
        Parser::new_ext(source, Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS)
            .into_offset_iter()
    {
        if depth == 0 && !range.is_empty() {
            if let Event::Start(Tag::Heading { level, .. }) = &event {
                let level = *level as usize;
                headings.retain(|(n, _)| *n < level);
                let name = source[range.clone()]
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .trim_matches('#')
                    .trim();
                headings.push((level, name.to_owned()));
            }
            result.push(Fragment {
                section: headings
                    .iter()
                    .map(|(_, s)| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" / "),
                start: range.start,
                text: &source[range],
            });
        }
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    result
}
