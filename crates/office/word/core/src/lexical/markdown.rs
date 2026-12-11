//! Bidirectional CommonMark / GFM Markdown ↔ [`LexicalDocument`] parser and renderer.

use crate::lexical::{LexicalBlock, LexicalDocument, LexicalTextRun};
use crate::types::{HeadingLevel, TextFormatMask};

/// Parses CommonMark / GFM Markdown into a [`LexicalDocument`].
pub(crate) fn parse_markdown_document(md: &str) -> LexicalDocument {
    let normalized = md.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut blocks = Vec::new();
    let mut idx = 0usize;

    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            idx += 1;
            continue;
        }

        // 1. Fenced code block (``` or ~~~).
        if let Some((fence_char, fence_len, lang)) = parse_code_fence_open(trimmed) {
            idx += 1;
            let mut code_lines = Vec::new();
            while idx < lines.len() {
                if is_code_fence_close(lines[idx].trim(), fence_char, fence_len) {
                    idx += 1;
                    break;
                }
                code_lines.push(lines[idx]);
                idx += 1;
            }
            blocks.push(LexicalBlock::CodeBlock {
                language: lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        // 2. Horizontal rule (---, ***, ___).
        if is_horizontal_rule(trimmed) {
            blocks.push(LexicalBlock::HorizontalRule);
            idx += 1;
            continue;
        }

        // 3. ATX Heading (# .. ######).
        if let Some((level, content)) = parse_atx_heading(trimmed) {
            blocks.push(LexicalBlock::Heading {
                level,
                runs: parse_inline_markdown(content),
            });
            idx += 1;
            continue;
        }

        // 4. Blockquote (> ...).
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            while idx < lines.len() {
                let t = lines[idx].trim();
                if let Some(rest) = t.strip_prefix('>') {
                    let stripped = rest.strip_prefix(' ').unwrap_or(rest);
                    quote_lines.push(stripped);
                    idx += 1;
                } else {
                    break;
                }
            }
            let joined = quote_lines.join("\n");
            blocks.push(LexicalBlock::Quote {
                runs: parse_inline_markdown(&joined),
            });
            continue;
        }

        // 5. GFM pipe table (header row + separator row).
        if idx + 1 < lines.len()
            && looks_like_table_row(trimmed)
            && is_table_separator(lines[idx + 1].trim())
        {
            let mut rows = vec![split_table_row(trimmed)];
            idx += 2;
            while idx < lines.len() {
                let row_trimmed = lines[idx].trim();
                if row_trimmed.is_empty() || !looks_like_table_row(row_trimmed) {
                    break;
                }
                rows.push(split_table_row(row_trimmed));
                idx += 1;
            }
            blocks.push(LexicalBlock::Table { rows });
            continue;
        }

        // 6. Ordered or unordered list item.
        if let Some((ordered, indent, marker, content)) = parse_list_item(line) {
            blocks.push(LexicalBlock::ListItem {
                ordered,
                indent,
                marker,
                runs: parse_inline_markdown(content),
            });
            idx += 1;
            continue;
        }

        // 7. Paragraph: collect contiguous non-blank plain lines.
        let mut para_lines = vec![line.trim_end()];
        idx += 1;
        while idx < lines.len() {
            let next = lines[idx];
            let next_trimmed = next.trim();
            if next_trimmed.is_empty()
                || parse_code_fence_open(next_trimmed).is_some()
                || is_horizontal_rule(next_trimmed)
                || parse_atx_heading(next_trimmed).is_some()
                || next_trimmed.starts_with('>')
                || parse_list_item(next).is_some()
                || (idx + 1 < lines.len()
                    && looks_like_table_row(next_trimmed)
                    && is_table_separator(lines[idx + 1].trim()))
            {
                break;
            }
            para_lines.push(next.trim_end());
            idx += 1;
        }
        let joined = para_lines.join("\n");
        blocks.push(LexicalBlock::Paragraph {
            runs: parse_inline_markdown(&joined),
        });
    }

    LexicalDocument::new(blocks)
}

/// Renders a [`LexicalDocument`] into clean CommonMark / GFM Markdown.
pub(crate) fn render_markdown_document(doc: &LexicalDocument) -> String {
    let mut out = String::new();
    let mut prev_was_list = false;

    for block in &doc.blocks {
        if let LexicalBlock::RawOpaque { plain_text, .. } = block
            && plain_text.is_empty()
        {
            continue;
        }

        let is_list = matches!(block, LexicalBlock::ListItem { .. });
        if !out.is_empty() {
            if prev_was_list && is_list {
                out.push('\n');
            } else {
                out.push_str("\n\n");
            }
        }

        match block {
            LexicalBlock::Paragraph { runs } => {
                out.push_str(&render_runs_markdown(runs));
            }
            LexicalBlock::Heading { level, runs } => {
                for _ in 0..level.get() {
                    out.push('#');
                }
                out.push(' ');
                out.push_str(&render_runs_markdown(runs));
            }
            LexicalBlock::ListItem {
                ordered,
                indent,
                marker,
                runs,
            } => {
                for _ in 0..usize::from(*indent) {
                    out.push_str("  ");
                }
                let effective_marker = if marker.is_empty() {
                    if *ordered { "1." } else { "-" }
                } else {
                    marker.as_str()
                };
                out.push_str(effective_marker);
                out.push(' ');
                out.push_str(&render_runs_markdown(runs));
            }
            LexicalBlock::Quote { runs } => {
                let rendered = render_runs_markdown(runs);
                for (line_idx, line) in rendered.split('\n').enumerate() {
                    if line_idx > 0 {
                        out.push('\n');
                    }
                    out.push_str("> ");
                    out.push_str(line);
                }
            }
            LexicalBlock::CodeBlock { language, code } => {
                let fence_len = longest_backtick_run(code).saturating_add(1).max(3);
                for _ in 0..fence_len {
                    out.push('`');
                }
                if let Some(lang) = language {
                    out.push_str(lang);
                }
                out.push('\n');
                out.push_str(code);
                out.push('\n');
                for _ in 0..fence_len {
                    out.push('`');
                }
            }
            LexicalBlock::Table { rows } => {
                render_table_markdown(&mut out, rows);
            }
            LexicalBlock::HorizontalRule => {
                out.push_str("---");
            }
            LexicalBlock::Image { asset, alt } => {
                out.push_str("![");
                out.push_str(alt);
                out.push_str("](");
                out.push_str(asset.blob_ref.as_str());
                out.push(')');
            }
            LexicalBlock::RawOpaque { plain_text, .. } => {
                out.push_str(plain_text);
            }
        }

        prev_was_list = is_list;
    }

    out
}

fn render_runs_markdown(runs: &[LexicalTextRun]) -> String {
    let mut out = String::new();
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        let formatted = format_run_markdown(&run.text, run.format);
        if let Some(ref url) = run.link_url {
            out.push('[');
            out.push_str(&formatted);
            out.push_str("](");
            out.push_str(url);
            out.push(')');
        } else {
            out.push_str(&formatted);
        }
    }
    out
}

fn longest_backtick_run(text: &str) -> usize {
    let mut max_run = 0usize;
    let mut current = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            current += 1;
            max_run = max_run.max(current);
        } else {
            current = 0;
        }
    }
    max_run
}

fn format_inline_code(text: &str) -> String {
    let ticks = longest_backtick_run(text) + 1;
    let delim: String = std::iter::repeat_n('`', ticks).collect();
    if text.starts_with('`') || text.ends_with('`') {
        format!("{delim} {text} {delim}")
    } else {
        format!("{delim}{text}{delim}")
    }
}

fn format_run_markdown(text: &str, format: TextFormatMask) -> String {
    let mut s = if format.contains(TextFormatMask::CODE) {
        format_inline_code(text)
    } else {
        text.to_owned()
    };
    if format.contains(TextFormatMask::BOLD) && format.contains(TextFormatMask::ITALIC) {
        s = format!("***{s}***");
    } else if format.contains(TextFormatMask::BOLD) {
        s = format!("**{s}**");
    } else if format.contains(TextFormatMask::ITALIC) {
        s = format!("*{s}*");
    }
    if format.contains(TextFormatMask::STRIKETHROUGH) {
        s = format!("~~{s}~~");
    }
    s
}

fn render_table_markdown(out: &mut String, rows: &[Vec<String>]) {
    if rows.is_empty() {
        return;
    }
    let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    if col_count == 0 {
        return;
    }
    for (row_idx, row) in rows.iter().enumerate() {
        if row_idx > 0 {
            out.push('\n');
        }
        out.push('|');
        for col_idx in 0..col_count {
            let cell = row.get(col_idx).map_or("", String::as_str);
            out.push(' ');
            out.push_str(&cell.replace('|', "\\|").replace('\n', " "));
            out.push_str(" |");
        }
        if row_idx == 0 {
            out.push('\n');
            out.push('|');
            for _ in 0..col_count {
                out.push_str(" --- |");
            }
        }
    }
}

fn parse_code_fence_open(trimmed: &str) -> Option<(char, usize, Option<String>)> {
    let fence_char = trimmed.chars().next()?;
    if fence_char != '`' && fence_char != '~' {
        return None;
    }
    let fence_len = trimmed.chars().take_while(|&c| c == fence_char).count();
    if fence_len < 3 {
        return None;
    }
    let rest = trimmed[fence_len * fence_char.len_utf8()..].trim();
    if fence_char == '`' && rest.contains('`') {
        return None;
    }
    let lang = (!rest.is_empty()).then(|| rest.to_owned());
    Some((fence_char, fence_len, lang))
}

fn is_code_fence_close(trimmed: &str, fence_char: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == fence_char).count();
    count >= min_len && trimmed[count * fence_char.len_utf8()..].trim().is_empty()
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    let mut marker: Option<char> = None;
    let mut count: usize = 0;
    for ch in trimmed.chars() {
        if ch.is_whitespace() {
            continue;
        }
        if matches!(ch, '-' | '*' | '_') {
            if let Some(m) = marker {
                if m != ch {
                    return false;
                }
            } else {
                marker = Some(ch);
            }
            count += 1;
        } else {
            return false;
        }
    }
    count >= 3
}

fn parse_atx_heading(trimmed: &str) -> Option<(HeadingLevel, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let level = HeadingLevel::new(hashes as u8).ok()?;
    // CommonMark §4.2: optional closing sequence of `#`s must be preceded by whitespace
    // (or be the entire content) so headings like `# C#` and `## F#` remain intact.
    let body = rest.trim();
    let without_trailing_hashes = body.trim_end_matches('#');
    let content = if without_trailing_hashes.is_empty() {
        ""
    } else if without_trailing_hashes.len() < body.len()
        && without_trailing_hashes.ends_with([' ', '\t'])
    {
        without_trailing_hashes.trim_end()
    } else {
        body
    };
    Some((level, content))
}

fn parse_list_item(line: &str) -> Option<(bool, u8, String, &str)> {
    let leading_spaces = line
        .chars()
        .take_while(|&c| c == ' ' || c == '\t')
        .map(|c| if c == '\t' { 2usize } else { 1usize })
        .sum::<usize>();
    let indent = (leading_spaces / 2).min(usize::from(u8::MAX)) as u8;
    let trimmed = line.trim_start_matches([' ', '\t']);

    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        let marker = trimmed[..1].to_owned();
        return Some((false, indent, marker, rest));
    }

    let digit_len = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digit_len > 0 && digit_len <= 9 {
        let after_digits = &trimmed[digit_len..];
        if let Some(rest) = after_digits
            .strip_prefix(". ")
            .or_else(|| after_digits.strip_prefix(") "))
        {
            let marker = trimmed[..digit_len + 1].to_owned();
            return Some((true, indent, marker, rest));
        }
    }

    None
}

fn looks_like_table_row(trimmed: &str) -> bool {
    trimmed.contains('|')
}

fn is_table_separator(trimmed: &str) -> bool {
    if !trimmed.contains('|') {
        return false;
    }
    let cells = split_table_row(trimmed);
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let c = cell.trim();
            !c.is_empty()
                && c.chars().all(|ch| matches!(ch, '-' | ':' | ' '))
                && c.chars().any(|ch| ch == '-')
        })
}

fn split_table_row(trimmed: &str) -> Vec<String> {
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed.strip_prefix('|').unwrap_or(trimmed));
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            let _ = chars.next();
            current.push('|');
        } else if ch == '|' {
            cells.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    cells.push(current.trim().to_owned());
    cells
}

/// Parses inline Markdown syntax (`**bold**`, `*italic*`, `***bold+italic***`,
/// `~~strike~~`, `` `code` ``, `[text](url)`) into [`LexicalTextRun`]s.
pub(crate) fn parse_inline_markdown(input: &str) -> Vec<LexicalTextRun> {
    let mut runs = Vec::new();
    parse_inline_with_mask(input, TextFormatMask::NONE, None, &mut runs);
    coalesce_runs(runs)
}

fn parse_inline_with_mask(
    input: &str,
    base_format: TextFormatMask,
    link_url: Option<&str>,
    out: &mut Vec<LexicalTextRun>,
) {
    let bytes = input.as_bytes();
    let mut idx = 0usize;
    let mut plain_start = 0usize;

    let flush_plain = |start: usize, end: usize, out: &mut Vec<LexicalTextRun>| {
        if end > start {
            out.push(LexicalTextRun {
                text: input[start..end].to_owned(),
                format: base_format,
                link_url: link_url.map(str::to_owned),
            });
        }
    };

    while idx < bytes.len() {
        let rest = &input[idx..];

        // 1. Backslash escape for ASCII punctuation (`\*`, `\\`, `\_`, `` \` ``, `\~`, etc.).
        if let Some(after_slash) = rest.strip_prefix('\\')
            && let Some(escaped) = after_slash.chars().next()
            && escaped.is_ascii_punctuation()
        {
            flush_plain(plain_start, idx, out);
            out.push(LexicalTextRun {
                text: escaped.to_string(),
                format: base_format,
                link_url: link_url.map(str::to_owned),
            });
            idx += 1 + escaped.len_utf8();
            plain_start = idx;
            continue;
        }

        // 2. Inline code span: one or more backticks (`...`, ``...``).
        if rest.starts_with('`') {
            let tick_len = rest.bytes().take_while(|&b| b == b'`').count();
            let delim = &rest[..tick_len];
            let after_open = &rest[tick_len..];
            if let Some(close) = find_closing_code_span(after_open, delim) {
                let raw_code = &after_open[..close];
                let code_text = if raw_code.len() >= 2
                    && raw_code.starts_with(' ')
                    && raw_code.ends_with(' ')
                    && raw_code.bytes().any(|b| b != b' ')
                {
                    &raw_code[1..raw_code.len() - 1]
                } else {
                    raw_code
                };
                if !code_text.is_empty() {
                    flush_plain(plain_start, idx, out);
                    out.push(LexicalTextRun {
                        text: code_text.to_owned(),
                        format: base_format | TextFormatMask::CODE,
                        link_url: link_url.map(str::to_owned),
                    });
                    idx += tick_len + close + tick_len;
                    plain_start = idx;
                    continue;
                }
            }
        }

        // 3. Do not misparse Markdown image syntax `![alt](url)` as literal `!` + hyperlink.
        if rest.starts_with("![")
            && let Some((_, _, link_consumed)) = parse_markdown_link(&rest[1..])
        {
            idx += 1 + link_consumed;
            continue;
        }

        // 4. Link: `[label](url)` (only when not already inside a link).
        if link_url.is_none()
            && rest.starts_with('[')
            && let Some((label, url, consumed)) = parse_markdown_link(rest)
        {
            flush_plain(plain_start, idx, out);
            parse_inline_with_mask(label, base_format, Some(url), out);
            idx += consumed;
            plain_start = idx;
            continue;
        }

        // 5. Delimited inline formatting (`***`, `___`, `**`, `__`, `~~`, `*`, `_`).
        if let Some((delim, flag)) = match_inline_delim(input, idx) {
            let after_open = &rest[delim.len()..];
            if let Some(close) = find_closing_delim(after_open, delim)
                && close > 0
            {
                flush_plain(plain_start, idx, out);
                parse_inline_with_mask(&after_open[..close], base_format | flag, link_url, out);
                idx += delim.len() + close + delim.len();
                plain_start = idx;
                continue;
            }
        }

        let ch_len = rest.chars().next().map_or(1, char::len_utf8);
        idx += ch_len;
    }

    flush_plain(plain_start, bytes.len(), out);
}

fn find_closing_code_span(haystack: &str, delim: &str) -> Option<usize> {
    let len = delim.len();
    let bytes = haystack.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let run_len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if run_len == len {
                return Some(i);
            }
            i += run_len;
        } else {
            i += 1;
        }
    }
    None
}

fn is_word_boundary_before(input: &str, idx: usize) -> bool {
    input[..idx]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric())
}

fn is_word_boundary_after(haystack: &str, end_idx: usize) -> bool {
    haystack[end_idx..]
        .chars()
        .next()
        .is_none_or(|c| !c.is_alphanumeric())
}

fn match_inline_delim(input: &str, idx: usize) -> Option<(&'static str, TextFormatMask)> {
    let rest = &input[idx..];
    if rest.starts_with("***") {
        Some(("***", TextFormatMask::BOLD | TextFormatMask::ITALIC))
    } else if rest.starts_with("___") && is_word_boundary_before(input, idx) {
        Some(("___", TextFormatMask::BOLD | TextFormatMask::ITALIC))
    } else if rest.starts_with("**") {
        Some(("**", TextFormatMask::BOLD))
    } else if rest.starts_with("__") && is_word_boundary_before(input, idx) {
        Some(("__", TextFormatMask::BOLD))
    } else if rest.starts_with("~~") {
        Some(("~~", TextFormatMask::STRIKETHROUGH))
    } else if rest.starts_with('*') && !rest.starts_with("* ") {
        Some(("*", TextFormatMask::ITALIC))
    } else if rest.starts_with('_')
        && !rest.starts_with("_ ")
        && is_word_boundary_before(input, idx)
    {
        Some(("_", TextFormatMask::ITALIC))
    } else {
        None
    }
}

fn find_closing_delim(haystack: &str, delim: &str) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let dlen = delim.len();
    let dchar = delim.as_bytes()[0];
    let is_underscore = dchar == b'_';
    let mut i = 0usize;

    while i + dlen <= bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            let next_len = haystack[i + 1..].chars().next().map_or(1, char::len_utf8);
            i += 1 + next_len;
            continue;
        }
        if haystack[i..].starts_with(delim) {
            let prev_same = i > 0 && bytes[i - 1] == dchar;
            let next_same = i + dlen < bytes.len() && bytes[i + dlen] == dchar;
            if dlen == 1 && (prev_same || next_same) {
                i += 1;
                continue;
            }
            if is_underscore && !is_word_boundary_after(haystack, i + dlen) {
                i += 1;
                continue;
            }
            return Some(i);
        }
        i += haystack[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn parse_markdown_link(rest: &str) -> Option<(&str, &str, usize)> {
    let after_open = rest.strip_prefix('[')?;
    let close_bracket = after_open.find(']')?;
    let label = &after_open[..close_bracket];
    let after_bracket = &after_open[close_bracket + 1..];
    let after_paren = after_bracket.strip_prefix('(')?;
    let close_paren = after_paren.find(')')?;
    let url = after_paren[..close_paren].trim();
    if url.is_empty() {
        return None;
    }
    let consumed = 1 + close_bracket + 1 + 1 + close_paren + 1;
    Some((label, url, consumed))
}

fn coalesce_runs(runs: Vec<LexicalTextRun>) -> Vec<LexicalTextRun> {
    let mut merged: Vec<LexicalTextRun> = Vec::with_capacity(runs.len());
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        if let Some(last) = merged.last_mut()
            && last.format == run.format
            && last.link_url == run.link_url
        {
            last.text.push_str(&run.text);
            continue;
        }
        merged.push(run);
    }
    merged
}
