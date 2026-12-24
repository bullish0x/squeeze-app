//! Yes/no questions about one post, answered by a decision model in this computer's own Ollama.
//! The request is built from an allow-list, like a chat job: one model that is already here, plain text, no tools.
use super::{agent, ollama_url, work_url};
use serde_json::{json, Map, Value};

pub const KIND: &str = "ollama.decide";
/// The first Ollama that can run the archive's decision model.
const NEEDS_OLLAMA: [u64; 3] = [0, 40, 9];

/// True when this version text ("0.40.25", "0.41.0-rc1") is new enough.
fn new_enough(version: &str) -> bool {
    let mut parts = version.split(['.', '-', '+']).map(|p| p.parse::<u64>().ok());
    let mut next = || parts.next().flatten();
    match (next(), next(), next()) {
        (Some(a), Some(b), Some(c)) => [a, b, c] >= NEEDS_OLLAMA,
        _ => false,
    }
}

pub fn supported() -> bool {
    agent(5).get(&format!("{}/api/version", ollama_url())).call().ok()
        .and_then(|r| r.into_json::<Value>().ok())
        .and_then(|v| v["version"].as_str().map(new_enough)).unwrap_or(false)
}

fn text(value: &Value, limit: usize) -> Result<Value, String> {
    value.as_str().filter(|s| s.len() <= limit).map(|s| json!(s)).ok_or_else(|| "bad question".into())
}

fn request(input: &Value, installed: &[Value]) -> Result<Value, String> {
    let model = input["model"].as_str().ok_or("missing model")?;
    if !installed.iter().any(|m| m["name"].as_str() == Some(model)) { return Err("model not installed here".into()); }
    let mut state = Map::new();
    for (key, value) in input["state"].as_object().filter(|s| (1..=8).contains(&s.len())).ok_or("missing state")? {
        state.insert(key.clone(), match value.as_array() {
            Some(lines) if lines.len() <= 32 => Value::Array(lines.iter().map(|l| text(l, 8_000)).collect::<Result<_, _>>()?),
            Some(_) => return Err("too many lines".into()),
            None => text(value, 16_000)?,
        });
    }
    let mut questions = Map::new();
    for (name, asked) in input["questions"].as_object().filter(|q| (1..=8).contains(&q.len())).ok_or("missing questions")? {
        let kind = asked["type"].as_str().filter(|k| ["noul", "choice"].contains(k)).ok_or("unsupported question")?;
        let mut criteria = Map::new();
        for (key, value) in asked["criteria"].as_object().filter(|c| (2..=8).contains(&c.len())).ok_or("bad question")? {
            criteria.insert(key.clone(), text(value, 4_000)?);
        }
        questions.insert(name.clone(), json!({"type": kind, "instructions": text(&asked["instructions"], 8_000)?, "criteria": criteria}));
    }
    Ok(json!({"model": model, "state": state, "questions": questions}))
}

/// Only the numbers the archive asked for go back.
fn answers(response: &Value, request: &Value) -> Result<Value, String> {
    let mut out = Map::new();
    for name in request["questions"].as_object().into_iter().flat_map(|q| q.keys()) {
        let answer = &response["answers"][name];
        let clean = match answer["type"].as_str() {
            Some("noul") => json!({"type": "noul", "noul": answer["noul"].as_f64().ok_or("incomplete answer")?}),
            Some("choice") => {
                let odds: Map<String, Value> = answer["probabilities"].as_object().ok_or("incomplete answer")?.iter()
                    .filter_map(|(k, v)| v.as_f64().map(|n| (k.clone(), json!(n)))).collect();
                json!({"type": "choice", "probabilities": odds})
            }
            _ => return Err("incomplete answer".into()),
        };
        out.insert(name.clone(), clean);
    }
    Ok(json!({"answers": out}))
}

pub fn run(job: &Value, installed: &[Value]) -> Result<Value, String> {
    let request = request(&job["input"], installed)?;
    let response: Value = agent(300).post(&format!("{}/v1/systemone", work_url())).send_json(&request)
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("ollama answered {code}"),
            ureq::Error::Transport(_) => "ollama unreachable".to_string(),
        })?.into_json().map_err(|e| e.to_string())?;
    answers(&response, &request)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> Value {
        json!({"model": "d3:4b", "state": {"post": "It is live", "before": ["gm"]}, "questions": {
            "keep": {"type": "noul", "instructions": "Fact?", "criteria": {"true": "yes", "false": "no"}},
            "verdict": {"type": "choice", "instructions": "Keep?", "criteria": {"keep": "yes", "skip": "no"}}}})
    }

    #[test]
    fn only_new_ollama_versions_are_offered_these_jobs() {
        for good in ["0.40.9", "0.40.25", "0.41.0-rc1", "1.0.0"] { assert!(new_enough(good), "{good}"); }
        for old in ["0.40.8", "0.12.11", "", "dev", "0.40"] { assert!(!new_enough(old), "{old}"); }
    }

    #[test]
    fn the_request_carries_nothing_the_hub_adds() {
        let here = [json!({"name": "d3:4b"})];
        assert_eq!(request(&job(), &here).unwrap(), job());
        let mut extra = job();
        extra["options"] = json!({"num_ctx": 9});
        extra["tools"] = json!([1]);
        extra["questions"]["keep"]["images"] = json!(["x"]);
        assert_eq!(request(&extra, &here).unwrap(), job());
        assert!(request(&job(), &[]).is_err());
        for (path, bad) in [("state", json!({})), ("questions", json!({})), ("questions", json!({"a": {"type": "score"}})), ("state", json!({"post": {"a": 1}}))] {
            let mut broken = job();
            broken[path] = bad;
            assert!(request(&broken, &here).is_err(), "{path}");
        }
    }

    #[test]
    fn only_the_numbers_go_back() {
        let asked = job();
        let reply = json!({"model": "d3:4b", "host": "my-pc", "answers": {"keep": {"type": "noul", "noul": 0.25},
            "verdict": {"type": "choice", "choice": "skip", "probabilities": {"keep": 0.25, "skip": 0.75}}, "other": {}}});
        assert_eq!(answers(&reply, &asked).unwrap(), json!({"answers": {"keep": {"type": "noul", "noul": 0.25},
            "verdict": {"type": "choice", "probabilities": {"keep": 0.25, "skip": 0.75}}}}));
        assert!(answers(&json!({"answers": {"keep": {"type": "noul", "noul": 0.5}}}), &asked).is_err());
    }
}
