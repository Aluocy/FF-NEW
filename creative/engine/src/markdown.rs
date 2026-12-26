#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownIssue {
    HeadingMissingSpace,
    HeadingJoinedWithText,
    UnorderedListMissingSpace,
    UnorderedListJoinedWithText,
    OrderedListMissingSpace,
    OrderedListJoinedWithText,
}

pub fn detect_markdown_issues(input: &str) -> Vec<MarkdownIssue> {
    let normalized = normalize_markdown(input);
    let mut issues = Vec::new();

    if input.contains("-**") {
        issues.push(MarkdownIssue::UnorderedListMissingSpace);
    }
    if input.contains("：-") || input.contains(":-") || input.contains("。-") {
        issues.push(MarkdownIssue::UnorderedListJoinedWithText);
    }
    if has_heading_missing_space(input) {
        issues.push(MarkdownIssue::HeadingMissingSpace);
    }
    if has_joined_heading(input) {
        issues.push(MarkdownIssue::HeadingJoinedWithText);
    }
    if has_ordered_list_missing_space(input) {
        issues.push(MarkdownIssue::OrderedListMissingSpace);
    }
    if input != normalized && has_ordered_list_joined_with_text(input) {
        issues.push(MarkdownIssue::OrderedListJoinedWithText);
    }

    issues
}

pub fn normalize_markdown(input: &str) -> String {
    let text = input.replace("\r\n", "\n").replace('\r', "\n");
    let text = normalize_compact_tables(&text);
    let text = normalize_horizontal_rule_boundaries(&text);
    let text = normalize_heading_boundaries(&text);
    let text = normalize_asterisk_list_boundaries(&text);
    let text = normalize_unordered_list_boundaries(&text);
    let text = normalize_ordered_list_boundaries(&text);
    let text = normalize_line_markers(&text);
    let text = normalize_heading_trailing_order_markers(&text);
    let text = normalize_bold_parenthetical_spacing(&text);
    let text = normalize_compact_heading_lines(&text);
    let text = normalize_bold_section_boundaries(&text);
    compact_blank_lines(&text)
}

fn normalize_compact_tables(input: &str) -> String {
    input
        .lines()
        .map(|line| normalize_compact_table_line(line).unwrap_or_else(|| line.to_string()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn normalize_compact_table_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let cells = split_pipe_cells(trimmed);
    if !looks_like_compact_table(trimmed, &cells) {
        return None;
    }

    let separator_start = find_separator_run(&cells)?;
    let column_count = separator_run_len(&cells, separator_start);
    if !(2..=8).contains(&column_count) || separator_start < column_count {
        return None;
    }

    let header_start = separator_start - column_count;
    let headers = &cells[header_start..separator_start];
    if headers
        .iter()
        .any(|cell| cell.trim().is_empty() || is_table_separator_cell(cell))
    {
        return None;
    }

    let data_cells = &cells[separator_start + column_count..];
    let row_count = data_cells.len() / column_count;
    if row_count == 0 {
        return None;
    }

    let mut output = Vec::with_capacity(row_count + 2);
    output.push(format_table_row(headers));
    let separators = std::iter::repeat("---")
        .take(column_count)
        .map(str::to_string)
        .collect::<Vec<_>>();
    output.push(format_table_row(&separators));

    for row in data_cells.chunks(column_count) {
        if row.len() == column_count {
            output.push(format_table_row(row));
        }
    }

    Some(output.join("\n"))
}

fn looks_like_compact_table(line: &str, cells: &[String]) -> bool {
    let pipe_count = line.matches('|').count();
    pipe_count >= 6
        && cells
            .iter()
            .filter(|cell| is_table_separator_cell(cell))
            .count()
            >= 2
}

fn split_pipe_cells(line: &str) -> Vec<String> {
    line.split('|')
        .map(|cell| cell.trim())
        .filter(|cell| !cell.is_empty())
        .map(|cell| cell.trim_matches('|').trim().to_string())
        .filter(|cell| !cell.is_empty())
        .collect()
}

fn find_separator_run(cells: &[String]) -> Option<usize> {
    let mut index = 0;
    while index < cells.len() {
        if !is_table_separator_cell(&cells[index]) {
            index += 1;
            continue;
        }

        let len = separator_run_len(cells, index);
        if len >= 2 {
            return Some(index);
        }
        index += len.max(1);
    }
    None
}

fn separator_run_len(cells: &[String], start: usize) -> usize {
    cells[start..]
        .iter()
        .take_while(|cell| is_table_separator_cell(cell))
        .count()
}

fn is_table_separator_cell(cell: &str) -> bool {
    let trimmed = cell.trim().trim_matches(':').trim();
    trimmed.len() >= 3 && trimmed.chars().all(|ch| ch == '-')
}

fn format_table_row<T: AsRef<str>>(cells: &[T]) -> String {
    format!(
        "| {} |",
        cells
            .iter()
            .map(|cell| cell.as_ref().trim())
            .collect::<Vec<_>>()
            .join(" | ")
    )
}

fn normalize_horizontal_rule_boundaries(input: &str) -> String {
    input
        .lines()
        .flat_map(|line| {
            let trimmed_end = line.trim_end();
            let Some(prefix) = trimmed_end.strip_suffix("---") else {
                return vec![line.to_string()];
            };
            let prefix = prefix.trim_end();
            if prefix.is_empty()
                || !prefix
                    .chars()
                    .next_back()
                    .is_some_and(is_horizontal_rule_boundary_before)
            {
                return vec![line.to_string()];
            }

            vec![prefix.to_string(), "---".to_string()]
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn normalize_heading_trailing_order_markers(input: &str) -> String {
    let lines: Vec<&str> = input.lines().collect();
    let mut output = Vec::with_capacity(lines.len());
    let mut pending_marker: Option<String> = None;

    for line in lines {
        if let Some(marker) = pending_marker.take() {
            if line.trim().is_empty() {
                output.push(line.to_string());
                pending_marker = Some(marker);
                continue;
            }
            output.push(format!("{} {}", marker, line.trim_start()));
            continue;
        }

        if let Some((heading, marker)) = split_heading_trailing_order_marker(line) {
            output.push(heading);
            pending_marker = Some(marker);
        } else {
            output.push(line.to_string());
        }
    }

    if let Some(marker) = pending_marker {
        output.push(marker);
    }

    output.join("\n")
}

fn split_heading_trailing_order_marker(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    let hash_count = trimmed.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&hash_count) {
        return None;
    }

    let content = trimmed[hash_count..].trim_start();
    let marker = trailing_order_marker(content)?;
    let title = content[..content.len() - marker.len()].trim_end();
    if title.chars().count() < 2 {
        return None;
    }

    Some((
        format!("{}{} {}", indent, "#".repeat(hash_count), title),
        marker,
    ))
}

fn trailing_order_marker(content: &str) -> Option<String> {
    let mut chars = content.char_indices().rev();
    let (_, last) = chars.next()?;
    if !matches!(last, '.' | '、' | '．') {
        return None;
    }

    let mut digit_start = None;
    for (index, ch) in chars.by_ref() {
        if ch.is_ascii_digit() {
            digit_start = Some(index);
            continue;
        }
        let start = digit_start?;
        if ch.is_whitespace() || matches!(ch, '.' | '、' | '．') {
            return None;
        }
        if !(is_cjk(ch) || matches!(ch, ')' | '）' | ':' | '：')) {
            return None;
        }
        return Some(content[start..].to_string());
    }

    None
}

fn normalize_bold_parenthetical_spacing(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(start) = rest.find("**") {
        output.push_str(&rest[..start]);
        let after_start = &rest[start + 2..];
        let Some(end) = after_start.find("**") else {
            output.push_str(&rest[start..]);
            return output;
        };

        let bold_text = &after_start[..end];
        let after_bold = &after_start[end + 2..];
        if bold_text.ends_with(char::is_whitespace) {
            if let Some(parenthetical_len) = leading_parenthetical_len(after_bold) {
                output.push_str("**");
                output.push_str(bold_text.trim_end());
                output.push(' ');
                output.push_str(after_bold[..parenthetical_len].trim());
                output.push_str("**");
                rest = &after_bold[parenthetical_len..];
                continue;
            }
        }

        output.push_str("**");
        output.push_str(bold_text);
        output.push_str("**");
        rest = after_bold;
    }

    output.push_str(rest);
    output
}

fn leading_parenthetical_len(input: &str) -> Option<usize> {
    let mut chars = input.char_indices();
    let (_, open) = chars.next()?;
    let close = match open {
        '(' => ')',
        '（' => '）',
        _ => return None,
    };

    for (index, ch) in chars {
        if ch == close {
            return Some(index + ch.len_utf8());
        }
        if ch == '\n' || ch == '|' || ch == '：' || ch == ':' {
            return None;
        }
    }

    None
}

fn normalize_compact_heading_lines(input: &str) -> String {
    input
        .lines()
        .flat_map(split_compact_heading_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn split_compact_heading_line(line: &str) -> Vec<String> {
    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    let hash_count = trimmed.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&hash_count) {
        return vec![line.to_string()];
    }

    let content = trimmed[hash_count..].trim_start();
    if content.is_empty() {
        return vec![line.to_string()];
    }

    let Some(split_at) = find_compact_heading_body_split(content) else {
        return vec![line.to_string()];
    };

    let title = content[..split_at].trim();
    let body = content[split_at..].trim();
    if title.is_empty() || body.is_empty() {
        return vec![line.to_string()];
    }

    vec![
        format!("{}{} {}", indent, "#".repeat(hash_count), title),
        String::new(),
        body.to_string(),
    ]
}

fn find_compact_heading_body_split(content: &str) -> Option<usize> {
    if let Some(index) = find_bold_heading_body_split(content) {
        return Some(index);
    }

    content
        .char_indices()
        .filter_map(|(index, _)| {
            let prefix = content[..index].trim();
            let suffix = content[index..].trim_start();
            if prefix.chars().count() < 2 {
                return None;
            }
            if !is_body_starter_text(suffix) {
                return None;
            }
            if !looks_like_compact_heading_title(prefix) {
                return None;
            }
            Some(index)
        })
        .next()
}

fn is_body_starter_text(value: &str) -> bool {
    [
        "该",
        "这",
        "其",
        "本文",
        "文档",
        "通过",
        "采用",
        "利用",
        "将",
        "从",
        "在",
        "为",
        "基于",
        "结合",
        "针对",
        "根据",
        "今天",
        "明天",
        "搜索结果",
        "虽然",
        "如果",
        "当前",
        "您提到",
        "它是",
        "这是",
    ]
    .iter()
    .any(|starter| value.starts_with(starter))
}

fn find_bold_heading_body_split(content: &str) -> Option<usize> {
    let index = content.find("**")?;
    let prefix = content[..index].trim();
    if prefix.chars().count() < 2 || !looks_like_compact_heading_title(prefix) {
        return None;
    }
    Some(index)
}

fn looks_like_compact_heading_title(prefix: &str) -> bool {
    let trimmed = prefix.trim_matches(|ch: char| ch.is_whitespace() || ch == '：' || ch == ':');
    if trimmed.chars().count() > 48 {
        return false;
    }

    let title_suffixes = [
        "体系",
        "系统",
        "服务",
        "配置",
        "设计",
        "管理",
        "情况",
        "简介",
        "总结",
        "结论",
        "原则",
        "一致性",
        "特点",
        "工作原理",
        "部署情况",
        "概述",
        "说明",
        "分析",
        "标准",
        "要求",
        "门槛",
        "清单",
        "方案",
        "建议",
        "价值",
        "逻辑",
        "模块",
        "主题",
        "框架",
        "范围",
        "能力",
        "概况",
        "资源",
        "网站",
        "状况",
        "预报",
        "展望",
        "节",
        "Resources",
        "Websites",
        "Tools",
        "Overview",
        "Summary",
        "Suggestions",
        "Recommendations",
        "Details",
        "Notes",
        "Conclusion",
        "Analysis",
        "Status",
        "Forecast",
    ];

    title_suffixes
        .iter()
        .any(|suffix| trimmed.ends_with(suffix))
        || trimmed.chars().next().is_some_and(|ch| ch.is_ascii_digit())
}

fn normalize_bold_section_boundaries(input: &str) -> String {
    let text = [
        ("。**温馨提示**", "。\n\n**温馨提示**"),
        ("。**提示**", "。\n\n**提示**"),
        ("。**注意**", "。\n\n**注意**"),
        ("。**总结**", "。\n\n**总结**"),
        ("。**结论**", "。\n\n**结论**"),
        ("。*注：", "。\n\n*注："),
    ]
    .into_iter()
    .fold(input.to_string(), |text, (from, to)| text.replace(from, to));

    split_inline_bold_heading_body_boundaries(&text)
}

fn split_inline_bold_heading_body_boundaries(input: &str) -> String {
    let mut output = String::with_capacity(input.len() + 16);
    let mut rest = input;

    while let Some(start) = rest.find("**") {
        output.push_str(&rest[..start]);
        let after_start = &rest[start + 2..];
        let Some(end) = after_start.find("**") else {
            output.push_str(&rest[start..]);
            return output;
        };

        let bold_text = &after_start[..end];
        let after_bold = &after_start[end + 2..];
        let body = after_bold.trim_start();
        let looks_like_heading = looks_like_compact_heading_title(bold_text);
        if looks_like_heading
            && !output.ends_with('\n')
            && output
                .chars()
                .rev()
                .find(|ch| !ch.is_whitespace())
                .is_some_and(is_bold_section_boundary_before)
        {
            output.push('\n');
        }
        if looks_like_heading && is_body_starter_text(body) && !body.is_empty() {
            output.push_str("**");
            output.push_str(bold_text.trim());
            output.push_str("**\n\n");
            rest = body;
            continue;
        }

        output.push_str("**");
        output.push_str(bold_text);
        output.push_str("**");
        rest = after_bold;
    }

    output.push_str(rest);
    output
}

fn is_bold_section_boundary_before(ch: char) -> bool {
    matches!(ch, '：' | ':' | '。' | '！' | '!' | '？' | '?' | '；' | ';')
}

fn normalize_heading_boundaries(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::with_capacity(input.len() + 32);
    let mut index = 0;

    while index < chars.len() {
        if chars[index] == '#' {
            let hash_count = count_same(&chars, index, '#');
            if (1..=6).contains(&hash_count)
                && is_markdown_heading_candidate(&chars, index, hash_count)
            {
                if !output.is_empty() && !output.ends_with('\n') {
                    output.push_str("\n\n");
                }
                for _ in 0..hash_count {
                    output.push('#');
                }
                output.push(' ');
                index += hash_count;
                while index < chars.len() && chars[index].is_whitespace() && chars[index] != '\n' {
                    index += 1;
                }
                continue;
            }
        }

        output.push(chars[index]);
        index += 1;
    }

    output
}

fn normalize_unordered_list_boundaries(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::with_capacity(input.len() + 32);
    let mut index = 0;

    while index < chars.len() {
        if chars[index] == '-' && is_unordered_list_candidate(&chars, index) {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            output.push_str("- ");
            index += 1;
            while index < chars.len() && chars[index].is_whitespace() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }

        output.push(chars[index]);
        index += 1;
    }

    output
}

fn normalize_asterisk_list_boundaries(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::with_capacity(input.len() + 32);
    let mut index = 0;

    while index < chars.len() {
        if chars[index] == '*' && is_asterisk_list_candidate(&chars, index) {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            output.push_str("- ");
            index += 1;
            while index < chars.len() && chars[index].is_whitespace() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }

        output.push(chars[index]);
        index += 1;
    }

    output
}

fn normalize_ordered_list_boundaries(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::with_capacity(input.len() + 32);
    let mut index = 0;

    while index < chars.len() {
        if chars[index].is_ascii_digit() {
            let number_end = take_ascii_digits(&chars, index);
            if number_end < chars.len()
                && matches!(chars[number_end], '.' | '、')
                && is_ordered_list_candidate(&chars, index, number_end)
            {
                if !output.is_empty() && !output.ends_with('\n') {
                    output.push('\n');
                }
                for ch in &chars[index..=number_end] {
                    output.push(*ch);
                }
                output.push(' ');
                index = number_end + 1;
                while index < chars.len() && chars[index].is_whitespace() && chars[index] != '\n' {
                    index += 1;
                }
                continue;
            }
        }

        output.push(chars[index]);
        index += 1;
    }

    output
}

fn normalize_line_markers(input: &str) -> String {
    input
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            let indent = &line[..line.len() - trimmed.len()];
            if is_horizontal_rule_alias(trimmed) {
                return format!("{indent}---");
            }
            if trimmed.starts_with('#') {
                return format!("{indent}{}", normalize_heading_line(trimmed));
            }
            if let Some(rest) = trimmed.strip_prefix("-") {
                if rest.starts_with(char::is_whitespace) {
                    return line.to_string();
                }
                return format!("{indent}- {}", rest.trim_start());
            }

            if let Some((marker, rest)) = split_ordered_marker(trimmed) {
                if rest.starts_with(char::is_whitespace) {
                    return line.to_string();
                }
                return format!("{indent}{marker} {}", rest.trim_start());
            }

            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn normalize_heading_line(line: &str) -> String {
    let hash_count = line.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&hash_count) {
        return line.to_string();
    }

    let mut content = line[hash_count..].trim_start().to_string();
    let chars: Vec<char> = content.chars().collect();
    let number_end = if chars.first().is_some_and(|ch| ch.is_ascii_digit()) {
        take_ascii_digits(&chars, 0)
    } else {
        0
    };
    if number_end < chars.len()
        && number_end > 0
        && matches!(chars[number_end], '.' | '、')
        && chars
            .get(number_end + 1)
            .is_some_and(|ch| !ch.is_whitespace())
    {
        let mut fixed = String::new();
        for ch in &chars[..=number_end] {
            fixed.push(*ch);
        }
        fixed.push(' ');
        for ch in &chars[number_end + 1..] {
            fixed.push(*ch);
        }
        content = fixed;
    }

    format!("{} {}", "#".repeat(hash_count), content)
}

fn is_horizontal_rule_alias(line: &str) -> bool {
    matches!(line.trim(), "- --" | "- ---" | "- - -" | "-- -" | "---")
}

fn is_horizontal_rule_boundary_before(ch: char) -> bool {
    matches!(ch, '。' | '！' | '!' | '？' | '?' | '；' | ';' | ')' | '）') || is_cjk(ch)
}

fn compact_blank_lines(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut blank_count = 0;

    for line in input.lines() {
        if line.trim().is_empty() {
            blank_count += 1;
            if blank_count <= 1 {
                output.push('\n');
            }
            continue;
        }

        blank_count = 0;
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(line.trim_end());
        output.push('\n');
    }

    output.trim().to_string()
}

fn is_markdown_heading_candidate(chars: &[char], index: usize, hash_count: usize) -> bool {
    let prev = previous_non_whitespace(chars, index);
    let next_index = index + hash_count;
    let Some(next) = chars.get(next_index).copied() else {
        return false;
    };
    if next == '#' {
        return false;
    }

    if let Some(prev) = prev {
        if prev.is_ascii_alphanumeric() && !(hash_count >= 2 && next.is_whitespace()) {
            return false;
        }
    }

    hash_count >= 2
        || previous_is_line_start(chars, index)
        || prev.is_some_and(is_heading_boundary_before)
}

fn is_unordered_list_candidate(chars: &[char], index: usize) -> bool {
    let Some(next) = next_non_whitespace(chars, index + 1) else {
        return false;
    };
    if next.is_ascii_digit() {
        return false;
    }

    let prev = previous_non_whitespace(chars, index);
    if previous_is_line_start(chars, index) {
        return true;
    }

    if let Some(prev) = prev {
        if prev.is_ascii_alphanumeric() && next.is_ascii_alphanumeric() {
            return false;
        }
        if prev.is_ascii_digit() && next.is_ascii_digit() {
            return false;
        }
    }

    next == '*' || is_list_text_start(next)
}

fn is_asterisk_list_candidate(chars: &[char], index: usize) -> bool {
    if chars.get(index + 1).is_none_or(|ch| !ch.is_whitespace()) {
        return false;
    }
    let Some(next) = next_non_whitespace(chars, index + 1) else {
        return false;
    };
    if next.is_ascii_digit() {
        return false;
    }

    if previous_is_line_start(chars, index) {
        return true;
    }

    let Some(prev) = previous_non_whitespace(chars, index) else {
        return false;
    };
    if prev == '*' {
        return index >= 2 && chars[index - 2] == '*' && next == '*';
    }
    if next == '*' && previous_line_text_looks_like_heading(chars, index) {
        return true;
    }
    if prev.is_ascii_alphanumeric() && next.is_ascii_alphanumeric() {
        return false;
    }
    if prev.is_ascii_digit() && next.is_ascii_digit() {
        return false;
    }

    next == '*'
        && (is_list_boundary_before(prev)
            || is_cjk(prev)
            || prev == '/'
            || matches!(prev, '>' | '】' | '」' | '》'))
}

fn previous_line_text_looks_like_heading(chars: &[char], index: usize) -> bool {
    let line_start = chars[..index]
        .iter()
        .rposition(|ch| *ch == '\n')
        .map_or(0, |position| position + 1);
    let line_text: String = chars[line_start..index].iter().collect();
    let trimmed = line_text.trim();
    let without_hashes = trimmed
        .trim_start_matches('#')
        .trim_start_matches(char::is_whitespace);

    looks_like_compact_heading_title(without_hashes)
}

fn is_ordered_list_candidate(chars: &[char], index: usize, marker_index: usize) -> bool {
    let Some(next) = chars.get(marker_index + 1).copied() else {
        return false;
    };
    if next.is_ascii_digit() {
        return false;
    }

    previous_is_line_start(chars, index)
        || previous_non_whitespace(chars, index).is_some_and(is_list_boundary_before)
}

fn is_heading_boundary_before(ch: char) -> bool {
    matches!(
        ch,
        '：' | ':' | '。' | '.' | '！' | '!' | '？' | '?' | '；' | ';'
    )
}

fn is_list_boundary_before(ch: char) -> bool {
    is_heading_boundary_before(ch) || matches!(ch, ')' | '）')
}

fn is_list_text_start(ch: char) -> bool {
    ch == '*'
        || ch.is_ascii_alphabetic()
        || is_cjk(ch)
        || matches!(ch, '"' | '\'' | '`' | '“' | '‘' | '《' | '（' | '(')
}

fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

fn previous_is_line_start(chars: &[char], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let line_start = chars[..index]
        .iter()
        .rposition(|ch| *ch == '\n')
        .map_or(0, |position| position + 1);
    chars[line_start..index].iter().all(|ch| ch.is_whitespace())
}

fn previous_non_whitespace(chars: &[char], index: usize) -> Option<char> {
    chars[..index]
        .iter()
        .rev()
        .copied()
        .find(|ch| !ch.is_whitespace())
}

fn next_non_whitespace(chars: &[char], index: usize) -> Option<char> {
    chars[index..]
        .iter()
        .copied()
        .find(|ch| !ch.is_whitespace())
}

fn count_same(chars: &[char], index: usize, target: char) -> usize {
    chars[index..]
        .iter()
        .take_while(|ch| **ch == target)
        .count()
}

fn take_ascii_digits(chars: &[char], index: usize) -> usize {
    let mut end = index;
    while end < chars.len() && chars[end].is_ascii_digit() {
        end += 1;
    }
    end
}

fn split_ordered_marker(input: &str) -> Option<(&str, &str)> {
    let marker_end = input
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit())
        .last()
        .map(|(index, ch)| index + ch.len_utf8())?;
    let marker = input[marker_end..].chars().next()?;
    if !matches!(marker, '.' | '、') {
        return None;
    }
    let end = marker_end + marker.len_utf8();
    Some((&input[..end], &input[end..]))
}

fn has_heading_missing_space(input: &str) -> bool {
    input.lines().any(|line| {
        let trimmed = line.trim_start();
        let hash_count = trimmed.chars().take_while(|ch| *ch == '#').count();
        (1..=6).contains(&hash_count)
            && trimmed
                .chars()
                .nth(hash_count)
                .is_some_and(|ch| !ch.is_whitespace() && ch != '#')
    })
}

fn has_joined_heading(input: &str) -> bool {
    let chars: Vec<char> = input.chars().collect();
    (0..chars.len()).any(|index| {
        chars[index] == '#'
            && !previous_is_line_start(&chars, index)
            && is_markdown_heading_candidate(&chars, index, count_same(&chars, index, '#'))
    })
}

fn has_ordered_list_missing_space(input: &str) -> bool {
    input.lines().any(|line| {
        let trimmed = line.trim_start();
        split_ordered_marker(trimmed)
            .is_some_and(|(_, rest)| !rest.is_empty() && !rest.starts_with(char::is_whitespace))
    })
}

fn has_ordered_list_joined_with_text(input: &str) -> bool {
    let chars: Vec<char> = input.chars().collect();
    (0..chars.len()).any(|index| {
        chars[index].is_ascii_digit() && !previous_is_line_start(&chars, index) && {
            let number_end = take_ascii_digits(&chars, index);
            number_end < chars.len()
                && matches!(chars[number_end], '.' | '、')
                && is_ordered_list_candidate(&chars, index, number_end)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::normalize_markdown;

    #[test]
    fn normalizes_weather_list() {
        let input = "根据搜索结果，今天上海的天气预报如下：-**天气状况**：晴转多云-**气温范围**：12°C至20°C-**风向风力**：西北风，小于3级";
        let expected = "根据搜索结果，今天上海的天气预报如下：\n- **天气状况**：晴转多云\n- **气温范围**：12°C至20°C\n- **风向风力**：西北风，小于3级";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn normalizes_heading_and_list() {
        let input = "以下是具体分析：###1.力量来源不同-**超人**：速度来自生理机能。-**闪电侠**：速度来自神速力。";
        let expected = "以下是具体分析：\n\n### 1. 力量来源不同\n- **超人**：速度来自生理机能。\n- **闪电侠**：速度来自神速力。";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn does_not_break_issue_numbers_or_dates() {
        let input = "参考 Superman#199 和 TheFlash#175，日期是 2026-04-30，版本是 1.0。";
        assert_eq!(normalize_markdown(input), input);
    }

    #[test]
    fn is_idempotent() {
        let input = "建议：-查看手机天气-访问气象网站\n###标题\n1.第一步";
        let once = normalize_markdown(input);
        let twice = normalize_markdown(&once);
        assert_eq!(once, twice);
    }

    #[test]
    fn normalizes_horizontal_rule_alias() {
        let input = "### 五、风险与注意事项\n- --\n## 信息局限性说明搜索结果中**缺乏最新案例**。";
        let expected =
            "### 五、风险与注意事项\n---\n## 信息局限性说明\n\n搜索结果中**缺乏最新案例**。";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn normalizes_compact_markdown_table() {
        let input = "组件 | 推荐型号 | 说明 ||:---|:---|:---|| 处理器 (CPU) | Intel Core i5-14600K | 多核性能好 | 显卡 (GPU) | NVIDIA GeForce RTX 4060 | 支持 DLSS 3.0 |";
        let expected = "| 组件 | 推荐型号 | 说明 |\n| --- | --- | --- |\n| 处理器 (CPU) | Intel Core i5-14600K | 多核性能好 |\n| 显卡 (GPU) | NVIDIA GeForce RTX 4060 | 支持 DLSS 3.0 |";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn normalizes_compact_markdown_table_without_boundary_pipes() {
        let input =
            "组件 | 推荐型号 | 关键说明 |:---|:---|:---| 内存 (RAM) | 32GB DDR5 | 确保多任务流畅 |";
        let expected = "| 组件 | 推荐型号 | 关键说明 |\n| --- | --- | --- |\n| 内存 (RAM) | 32GB DDR5 | 确保多任务流畅 |";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn normalizes_spaced_compact_markdown_table_from_local_model() {
        let input = "|组件 |推荐型号 |关键说明 || :--- | :--- | :--- || **处理器 (CPU)** | Intel Core i5-14600K或 AMD Ryzen77700X |提供卓越的多核性能。 || **显卡 (GPU)** | NVIDIA GeForce RTX4060或 AMD Radeon RX7600 |支持最新光追技术。 |";
        let expected = "| 组件 | 推荐型号 | 关键说明 |\n| --- | --- | --- |\n| **处理器 (CPU)** | Intel Core i5-14600K或 AMD Ryzen77700X | 提供卓越的多核性能。 |\n| **显卡 (GPU)** | NVIDIA GeForce RTX4060或 AMD Radeon RX7600 | 支持最新光追技术。 |";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn splits_joined_horizontal_rules() {
        let input = "核心段落结束。---\n\n## 下一节这是正文。";
        let expected = "核心段落结束。\n---\n\n## 下一节\n\n这是正文。";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn splits_compact_heading_body_lines() {
        let input = "### Silent Hunter系统简介**Silent Hunter**是由中国航天科工集团研发。\n## 1. 顶层设计与规则体系该模块是系统的法律与标准基石。";
        let expected = "### Silent Hunter系统简介\n\n**Silent Hunter**是由中国航天科工集团研发。\n## 1. 顶层设计与规则体系\n\n该模块是系统的法律与标准基石。";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn splits_bold_tip_after_sentence() {
        let input = "- **风力**：南风为主，下午时段风力可能稍增至19公里/小时左右。**温馨提示**：当前紫外线指数极高。";
        let expected = "- **风力**：南风为主，下午时段风力可能稍增至19公里/小时左右。\n\n**温馨提示**：当前紫外线指数极高。";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn splits_heading_joined_after_ascii_text() {
        let input = "- **气压**：1005 hPa## 今日预报 (5月13日)\n- **最高/最低气温**：30°C /21°C";
        let expected =
            "- **气压**：1005 hPa\n\n## 今日预报 (5月13日)\n- **最高/最低气温**：30°C /21°C";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn moves_trailing_order_marker_from_heading() {
        let input = "### 5. 优化建议1.\n\n**核实总价**：请重新计算购物车总金额。";
        let expected = "### 5. 优化建议\n\n1. **核实总价**：请重新计算购物车总金额。";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn normalizes_bold_parenthetical_spacing() {
        let input = "| **处理器 **(CPU) | AMD Ryzen79800X3D |";
        let expected = "| **处理器 (CPU)** | AMD Ryzen79800X3D |";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn splits_list_item_starting_with_quote() {
        let input = "- 表头存在未命名列，分析时忽略。 - “型号”列混合了组件分类前缀。";
        let expected = "- 表头存在未命名列，分析时忽略。\n- “型号”列混合了组件分类前缀。";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn normalizes_compact_weather_sections_and_star_lists() {
        let input = "### 杭州近期天气概况根据最新数据（2026年5月14日），杭州当前及未来两天的天气情况如下：**当前天气状况*** **气温**：当前温度为 **26°C**。* **天气现象**：附近可能有零星小雨。**出行建议**今天外出建议携带雨具。";
        let expected = "### 杭州近期天气概况\n\n根据最新数据（2026年5月14日），杭州当前及未来两天的天气情况如下：\n**当前天气状况**\n- **气温**：当前温度为 **26°C**。\n- **天气现象**：附近可能有零星小雨。\n**出行建议**\n\n今天外出建议携带雨具。";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn normalizes_compact_recommendation_star_lists() {
        let input = "### 推荐植物查询网站* **中国植物志 (FRPS)** * **特点**：权威数据库。 * **网址**：http://www.iplant.cn/* **GBIF** * **网址**：https://www.gbif.org/";
        let expected = "### 推荐植物查询网站\n- **中国植物志 (FRPS)**\n- **特点**：权威数据库。\n- **网址**：http://www.iplant.cn/\n- **GBIF**\n- **网址**：https://www.gbif.org/";
        assert_eq!(normalize_markdown(input), expected);
    }

    #[test]
    fn normalizes_english_compact_heading_star_lists() {
        let input = "### Recommended Plant Inquiry Websites* **Flora Reipublicae Popularis Sinicae (FRPS)** * **Features**: Authoritative database. * **URL**: http://www.iplant.cn/* **GBIF** * **URL**: https://www.gbif.org/";
        let expected = "### Recommended Plant Inquiry Websites\n- **Flora Reipublicae Popularis Sinicae (FRPS)**\n- **Features**: Authoritative database.\n- **URL**: http://www.iplant.cn/\n- **GBIF**\n- **URL**: https://www.gbif.org/";
        assert_eq!(normalize_markdown(input), expected);
    }
}
