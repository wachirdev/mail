use regex::Regex;
use once_cell::sync::Lazy;

static EMAIL_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$").unwrap()
});

static DOMAIN_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(\.[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*$").unwrap()
});

pub fn validate_email(email: &str) -> bool {
    EMAIL_REGEX.is_match(email)
}

pub fn validate_domain(domain: &str) -> bool {
    DOMAIN_REGEX.is_match(domain)
}

pub fn validate_password(password: &str) -> Result<(), String> {
    if password.len() < 8 {
        return Err("Password must be at least 8 characters long".to_string());
    }

    if !password.chars().any(|c| c.is_uppercase()) {
        return Err("Password must contain at least one uppercase letter".to_string());
    }

    if !password.chars().any(|c| c.is_lowercase()) {
        return Err("Password must contain at least one lowercase letter".to_string());
    }

    if !password.chars().any(|c| c.is_digit(10)) {
        return Err("Password must contain at least one digit".to_string());
    }

    Ok(())
}

pub fn sanitize_html(html: &str) -> String {
    // Basic HTML sanitization - remove script tags and other potentially dangerous elements
    let script_regex = Regex::new(r"<script[^>]*>.*?</script>").unwrap();
    let cleaned = script_regex.replace_all(html, "");

    // Remove other potentially dangerous tags
    let dangerous_tags = ["<iframe", "<object", "<embed", "<form"];
    let mut result = cleaned.to_string();

    for tag in &dangerous_tags {
        result = result.replace(tag, "");
    }

    result
}

pub fn truncate_string(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", &s[..max_len.saturating_sub(3)])
    }
}

pub fn validate_campaign_subject(subject: &str) -> Result<(), String> {
    if subject.trim().is_empty() {
        return Err("Campaign subject cannot be empty".to_string());
    }

    if subject.len() > 255 {
        return Err("Campaign subject cannot exceed 255 characters".to_string());
    }

    Ok(())
}

pub fn validate_campaign_content(content: &str) -> Result<(), String> {
    if content.trim().is_empty() {
        return Err("Campaign content cannot be empty".to_string());
    }

    if content.len() > 1_000_000 { // 1MB limit
        return Err("Campaign content cannot exceed 1MB".to_string());
    }

    Ok(())
}

pub fn validate_merge_tags(content: &str) -> Vec<String> {
    let merge_tag_regex = Regex::new(r"\{\{([^}]+)\}\}").unwrap();
    merge_tag_regex
        .captures_iter(content)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .collect()
}
