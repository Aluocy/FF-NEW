use anchor::json::Value;
use anchor::{Error, Result};

pub const MAINSTREAM_SKILL_FRONTMATTER_KEYS: &[&str] = &[
    "name",
    "description",
    "license",
    "allowed-tools",
    "metadata",
];

pub fn strip_yaml_quotes(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed[1..trimmed.len() - 1].trim().to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn parse_skill_frontmatter(markdown: &str) -> serde_json::Map<String, Value> {
    let mut metadata = serde_json::Map::new();
    let normalized = markdown.trim_start_matches('\u{feff}');
    let Some(rest) = normalized.strip_prefix("---") else {
        return metadata;
    };
    let rest = rest.trim_start_matches(['\r', '\n']);
    let Some(end_index) = rest.find("\n---") else {
        return metadata;
    };

    for raw_line in rest[..end_index].lines() {
        if raw_line.starts_with(' ') || raw_line.starts_with('\t') {
            continue;
        }
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        metadata.insert(
            key.to_string(),
            Value::String(strip_yaml_quotes(value.trim())),
        );
    }
    metadata
}

pub fn extract_skill_frontmatter_text(markdown: &str) -> Option<String> {
    let normalized = markdown.trim_start_matches('\u{feff}');
    let rest = normalized
        .strip_prefix("---")?
        .trim_start_matches(['\r', '\n']);
    let end_index = rest.find("\n---")?;
    Some(rest[..end_index].to_string())
}

pub fn frontmatter_string(metadata: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    metadata
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

pub fn is_mainstream_skill_name(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 64
        && !value.starts_with('-')
        && !value.ends_with('-')
        && !value.contains("--")
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

pub fn validate_mainstream_skill_frontmatter(markdown: &str) -> Result<Vec<String>> {
    let Some(_) = extract_skill_frontmatter_text(markdown) else {
        return Err(Error::_unexpected(
            "SKILL.md 必须使用 YAML frontmatter，并以 --- 开始和结束",
        ));
    };
    let metadata = parse_skill_frontmatter(markdown);
    let mut warnings = Vec::new();
    let mut unexpected_keys = metadata
        .keys()
        .filter(|key| !MAINSTREAM_SKILL_FRONTMATTER_KEYS.contains(&key.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    unexpected_keys.sort();
    if !unexpected_keys.is_empty() {
        warnings.push(format!(
            "SKILL.md frontmatter 包含扩展字段: {}；平台会保留这些字段，但只解析主流字段 name、description、license、allowed-tools、metadata。",
            unexpected_keys.join(", ")
        ));
    }

    let name = frontmatter_string(&metadata, "name")
        .ok_or_else(|| Error::_unexpected("SKILL.md frontmatter 缺少 name"))?;
    if !is_mainstream_skill_name(&name) {
        return Err(Error::_unexpected(format!(
            "SKILL.md frontmatter 的 name 必须是 1-64 位小写 hyphen-case，只能包含小写字母、数字和连字符: {}",
            name
        )));
    }

    let description = frontmatter_string(&metadata, "description")
        .ok_or_else(|| Error::_unexpected("SKILL.md frontmatter 缺少 description"))?;
    if description.contains('<') || description.contains('>') {
        return Err(Error::_unexpected(
            "SKILL.md frontmatter 的 description 不能包含尖括号",
        ));
    }
    if description.chars().count() > 1024 {
        return Err(Error::_unexpected(
            "SKILL.md frontmatter 的 description 不能超过 1024 个字符",
        ));
    }

    Ok(warnings)
}

pub fn looks_like_env_name(value: &str) -> bool {
    let value = value.trim();
    if value.len() < 4
        || !value
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
    {
        return false;
    }
    value.ends_with("_KEY")
        || value.ends_with("_API_KEY")
        || value.ends_with("_TOKEN")
        || value.ends_with("_SECRET")
        || value.ends_with("_ACCESS_KEY")
        || value.ends_with("_USER")
        || value.ends_with("_PASS")
        || value.ends_with("_PASSWORD")
}

pub fn collect_env_names_from_text(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut current = String::new();
    for ch in text.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_' {
            current.push(ch);
            continue;
        }
        if looks_like_env_name(&current) && !names.iter().any(|name| name == &current) {
            names.push(current.clone());
        }
        current.clear();
    }
    names
}

pub fn required_env_from_markdown(markdown: &str) -> Vec<String> {
    let metadata = parse_skill_frontmatter(markdown);
    let mut names = Vec::new();
    if let Some(metadata_text) = frontmatter_string(&metadata, "metadata") {
        if let Ok(metadata_json) = serde_json::from_str::<Value>(&metadata_text) {
            if let Some(env_values) = metadata_json
                .get("openclaw")
                .and_then(|openclaw| openclaw.get("requires"))
                .and_then(|requires| requires.get("env"))
                .and_then(Value::as_array)
            {
                for env_value in env_values {
                    if let Some(env_name) = env_value
                        .as_str()
                        .map(str::trim)
                        .filter(|value| looks_like_env_name(value))
                    {
                        if !names.iter().any(|name| name == env_name) {
                            names.push(env_name.to_string());
                        }
                    }
                }
            }
        }
        for env_name in collect_env_names_from_text(&metadata_text) {
            if !names.iter().any(|name| name == &env_name) {
                names.push(env_name);
            }
        }
    }
    for env_name in collect_env_names_from_text(markdown) {
        if !names.iter().any(|name| name == &env_name) {
            names.push(env_name);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_mainstream_frontmatter() {
        let markdown = "---\nname: world-time\ndescription: Query world time.\n---\n";
        assert!(validate_mainstream_skill_frontmatter(markdown).is_ok());
    }

    #[test]
    fn rejects_private_frontmatter() {
        let markdown =
            "---\nname: world-time\ndescription: Query world time.\nplatform-field: 系统\n---\n";
        let warnings = validate_mainstream_skill_frontmatter(markdown).unwrap();
        assert_eq!(warnings.len(), 1);
    }
}
