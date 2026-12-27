//! Closed provider registry. Clients select ids, never a URL, header or program.
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub type Params = BTreeMap<String, Value>;

#[derive(Serialize)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub base: Option<&'static str>,
    pub models: Vec<Model>,
}
#[derive(Serialize)]
pub struct Model {
    pub id: &'static str,
    pub fields: Vec<Field>,
}
#[derive(Serialize)]
pub struct Field {
    pub key: &'static str,
    label: &'static str,
    pub default: Value,
    min: f64,
    max: f64,
    step: f64,
    choices: &'static [&'static str],
}
impl Field {
    fn accepts(&self, value: &Value) -> bool {
        if !self.choices.is_empty() {
            return value.as_str().is_some_and(|s| self.choices.contains(&s));
        }
        let Some(n) = value.as_f64() else {
            return false;
        };
        (self.min..=self.max).contains(&n)
            && (if self.step == 1.0 {
                value.is_u64()
            } else {
                (n / self.step - (n / self.step).round()).abs() < 1e-7
            })
    }
}
impl Provider {
    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }
}
impl Model {
    pub fn validate(&self, values: &Params) -> Option<Params> {
        if values
            .keys()
            .any(|k| !self.fields.iter().any(|f| f.key == k))
        {
            return None;
        }
        self.fields
            .iter()
            .map(|f| {
                let value = values.get(f.key).unwrap_or(&f.default);
                f.accepts(value).then(|| (f.key.to_owned(), value.clone()))
            })
            .collect()
    }
}

pub fn directory() -> Vec<Provider> {
    let number = |key, label, default, min, max, step| Field {
        key,
        label,
        default,
        min,
        max,
        step,
        choices: &[],
    };
    let limit = |key, n| number(key, "最大输出 Token", json!(n), 256., 8192., 1.);
    let effort = |key| Field {
        key,
        label: "推理强度",
        default: json!("low"),
        min: 0.,
        max: 0.,
        step: 0.,
        choices: &["low", "medium", "high"],
    };
    let sample = |id, key| Model {
        id,
        fields: vec![
            limit(key, 1024),
            number("temperature", "温度", json!(0.6), 0., 1., 0.01),
            number("top_p", "Top P", json!(1.0), 0.01, 1., 0.01),
        ],
    };
    let simple = |id| Model {
        id,
        fields: vec![limit("max_tokens", 2048)],
    };
    let api = |id, name, base, models| Provider {
        id,
        name,
        base: Some(base),
        models,
    };
    vec![
        Provider {
            id: "codex",
            name: "Codex",
            base: None,
            models: vec![
                Model {
                    id: "default",
                    fields: vec![],
                },
                Model {
                    id: "gpt-6.3-astra",
                    fields: vec![effort("effort")],
                },
                Model {
                    id: "gpt-6-luna",
                    fields: vec![effort("effort")],
                },
            ],
        },
        Provider {
            id: "grok-build",
            name: "Grok Build",
            base: None,
            models: vec![
                Model {
                    id: "default",
                    fields: vec![],
                },
                Model {
                    id: "grok-4.7",
                    fields: vec![],
                },
            ],
        },
        api(
            "openai",
            "OpenAI",
            "https://api.openai.com/v1",
            vec![
                sample("gpt-4.1-mini", "max_completion_tokens"),
                Model {
                    id: "gpt-5-mini",
                    fields: vec![
                        limit("max_completion_tokens", 2048),
                        effort("reasoning_effort"),
                    ],
                },
            ],
        ),
        api(
            "xai",
            "xAI",
            "https://api.x.ai/v1",
            vec![simple("grok-4.7")],
        ),
        api(
            "gemini",
            "Google Gemini",
            "https://generativelanguage.googleapis.com/v1beta/openai",
            vec![
                simple("gemini-3.8-flash"),
                Model {
                    id: "gemini-helium",
                    fields: vec![limit("max_tokens", 2048), effort("reasoning_effort")],
                },
            ],
        ),
        api(
            "claude",
            "Anthropic Claude",
            "https://api.anthropic.com/v1",
            vec![simple("claude-haiku-5-5"), simple("claude-sonnet-5-6")],
        ),
        api(
            "deepseek",
            "DeepSeek",
            "https://api.deepseek.com",
            vec![
                sample("deepseek-flash", "max_tokens"),
                sample("deepseek-v4-pro", "max_tokens"),
            ],
        ),
        api(
            "qwen",
            "通义千问 · 北京",
            "https://dashscope.aliyuncs.com/compatible-mode/v1",
            vec![
                sample("qwen-plus", "max_tokens"),
                sample("qwen-turbo", "max_tokens"),
            ],
        ),
        api(
            "kimi",
            "Kimi",
            "https://api.moonshot.cn/v1",
            vec![simple("kimi-k3.1-pro"), simple("kimi-k3.1-pro-highspeed")],
        ),
        api(
            "zhipu",
            "智谱 GLM",
            "https://open.bigmodel.cn/api/paas/v4",
            vec![simple("glm-5.4"), simple("glm-4.7-flash")],
        ),
        api(
            "doubao",
            "豆包 · 火山方舟",
            "https://ark.cn-beijing.volces.com/api/v3",
            vec![simple("doubao-seed-2-2-turbo-261215")],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_specific_fields_are_validated_on_the_server() {
        let d = directory();
        assert_eq!(d.iter().filter(|p| p.base.is_some()).count(), 9);
        let mut ids = std::collections::HashSet::new();
        for p in &d {
            assert!(ids.insert(p.id));
            if let Some(base) = p.base {
                assert!(base.starts_with("https://"))
            }
            for m in &p.models {
                let defaults = m.validate(&Params::new()).unwrap();
                assert_eq!(defaults.len(), m.fields.len());
                let mut params = defaults.clone();
                params.insert("url".into(), json!("http://localhost"));
                assert!(m.validate(&params).is_none());
                for k in defaults.keys() {
                    let mut bad = defaults.clone();
                    bad.insert(k.clone(), json!(-1));
                    assert!(m.validate(&bad).is_none());
                }
            }
        }
        let p = d.iter().find(|p| p.id == "openai").unwrap();
        let a = p.models[0].validate(&Params::new()).unwrap();
        assert!(p.models[1].validate(&a).is_none());
        assert!(!p.models[1]
            .validate(&Params::new())
            .unwrap()
            .contains_key("temperature"));
    }
}
