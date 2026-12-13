use reqwest::Client;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const MODEL: &str = "claude-sonnet-5-5";
const PROMPT: &str = include_str!("claude-prompt.txt");

#[tauri::command]
pub async fn analyze(
    client: tauri::State<'_, Client>,
    key: String,
    turns: Vec<Value>,
) -> Result<Value, String> {
    if !key.starts_with("sk-ant-api") {
        return Err("Add a Claude Console API key in Settings.".into());
    }
    if turns.is_empty() || turns.len() > 16 {
        return Err("Start a new chat to research another meal.".into());
    }
    let mut messages = Vec::new();
    for turn in turns {
        if turn["role"] == "assistant" {
            let replies = turn["replies"].as_array().ok_or("Start a new chat.")?;
            if replies.is_empty()
                || replies.len() > 3
                || replies.iter().any(|content| !content.is_array())
            {
                return Err("Start a new chat.".into());
            }
            // Replay signed search and thinking blocks exactly as Claude sent them.
            messages.extend(
                replies
                    .iter()
                    .map(|content| json!({"role":"assistant","content":content})),
            );
            continue;
        }
        let message = turn["text"].as_str().unwrap_or_default();
        if turn["role"] != "user" || message.chars().count() > 4000 {
            return Err("This message is too long.".into());
        }
        let mut content = Vec::new();
        if let Some(photo) = turn["photo"].as_str().filter(|p| !p.is_empty()) {
            if photo.len() > 3_000_000 || !photo.starts_with("/9j/") {
                return Err("Choose a smaller JPEG.".into());
            }
            content.push(json!({"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":photo}}));
        }
        if !message.trim().is_empty() {
            content.push(json!({"type":"text","text":message}));
        }
        messages.push(json!({"role":"user","content":content}));
    }
    let mut sources = BTreeSet::new();
    let mut searched = false;
    let mut replies = Vec::new();
    for _ in 0..3 {
        let response = client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model":MODEL, "max_tokens":6500, "system":PROMPT, "messages":messages,
                "thinking":{"type":"between_tools"}, "output_config":{"effort":"medium"},
                "tools":[{"type":"web_search_20250305","name":"web_search","max_uses":10}]
            }))
            .send()
            .await
            .map_err(|_| "Could not reach Claude.")?;
        let status = response.status();
        if !status.is_success() {
            return Err(match status.as_u16() {
                401 => "Claude rejected the API key.".into(),
                403 => "Enable web search for this key’s Claude Console workspace.".into(),
                429 => "Claude rate limit reached. Try again shortly.".into(),
                _ => format!(
                    "Claude returned HTTP {status}. Check your Console account and credits."
                ),
            });
        }
        let payload: Value = response
            .json()
            .await
            .map_err(|_| "Claude returned an unreadable response.")?;
        let content = payload["content"]
            .as_array()
            .ok_or("Claude returned no content.")?;
        replies.push(content.clone());
        let mut text = Vec::new();
        for block in content {
            if block["type"] == "web_search_tool_result" {
                if let Some(results) = block["content"].as_array() {
                    searched |= !results.is_empty();
                    for result in results {
                        remember_url(&result["url"], &mut sources);
                    }
                }
            }
            if block["type"] == "text" {
                if let Some(value) = block["text"].as_str() {
                    text.push(value);
                }
                if let Some(citations) = block["citations"].as_array() {
                    for citation in citations {
                        if citation["type"] == "web_search_result_location" {
                            remember_url(&citation["url"], &mut sources);
                        }
                    }
                }
            }
        }
        if payload["stop_reason"] == "pause_turn" {
            messages.push(json!({"role":"assistant","content":content}));
            continue;
        }
        if payload["stop_reason"] != "end_turn" {
            return Err(
                "Claude could not finish researching this meal. Try a shorter description.".into(),
            );
        }
        let text = text.concat();
        let start = text
            .find('{')
            .ok_or("Claude did not return meal data. Try again.")?;
        let end = text
            .rfind('}')
            .filter(|end| *end > start)
            .ok_or("Claude did not return meal data. Try again.")?;
        let reply: Value = serde_json::from_str(&text[start..=end])
            .map_err(|_| "Claude returned invalid meal data.")?;
        return Ok(
            json!({"reply":reply,"sources":sources,"searched":searched,"model":payload["model"],"replies":replies}),
        );
    }
    Err("Claude’s web search timed out. Try again.".into())
}

fn remember_url(value: &Value, sources: &mut BTreeSet<String>) {
    if let Some(raw) = value.as_str() {
        if let Ok(url) = reqwest::Url::parse(raw) {
            if url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
            {
                sources.insert(raw.to_owned());
            }
        }
    }
}
