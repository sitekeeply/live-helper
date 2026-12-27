use super::{Action, Proposal};

// Apply only to generated speech and bubbles, before TTS, display or history.
// Operator input bypasses this path. Never use audience names as patterns.
pub(super) fn remove_role_name(actions: &mut Vec<Proposal>, role: &str) {
    let name = role.trim();
    if name.is_empty() {
        return;
    }
    actions.retain_mut(|p| {
        let (Action::Speak { text } | Action::Bubble { text }) = &mut p.action else {
            return true;
        };
        if !text.contains(name) {
            return true;
        }
        *text = clean(text, name);
        !text.is_empty()
    });
}

fn clean(text: &str, name: &str) -> String {
    let mut result = String::new();
    for part in text.split_inclusive([
        '，', ',', '：', ':', '。', '！', '!', '？', '?', '；', ';', '、',
    ]) {
        if !part.contains(name) {
            result.push_str(part);
            continue;
        }
        let mut line = part.trim_start_matches(['【', '[', '（', '(', '「', '“', ' ']);
        if let Some(rest) = [
            "大家好我是",
            "这里是",
            "我是",
            "我叫",
            "我就是",
            "我是你们的",
            "我是你的",
            "助理",
            "",
        ]
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix)?.strip_prefix(name))
        {
            line = rest.trim_start_matches(['】', ']', '）', ')', '」', '”', ' ']);
            for ending in [
                "助理说",
                "助理",
                "说道",
                "说",
                "来啦",
                "来了",
                "报到",
                "在这里",
                "在这儿",
                "在此",
            ] {
                if let Some(rest) = line.strip_prefix(ending) {
                    line = rest;
                    break;
                }
            }
            line = line.trim_start_matches(['呀', '啦', '啊', '哦', '哟', '～', '~', ' ']);
            if line.chars().all(|c| !c.is_alphanumeric()) {
                continue;
            }
        }
        // The prompt normally prevents this. Preserve the rest of a
        // sentence if the model still uses the role in the third person.
        let line = line
            .replace(&format!("我是{name}"), "")
            .replace(&format!("我叫{name}"), "")
            .replace(name, "我");
        if line.chars().any(char::is_alphanumeric) {
            result.push_str(&line);
        }
    }
    result
        .trim()
        .trim_end_matches(['，', ',', '：', ':', '；', ';', '、'])
        .trim_end()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_keeps_the_viewer_but_omits_the_speaker() {
        for (input, output) in [
            ("小满：欢迎小安！", "欢迎小安！"),
            ("小满助理说：欢迎小安！", "欢迎小安！"),
            ("【小满】欢迎小安！", "欢迎小安！"),
            ("我是小满呀，欢迎小安！", "欢迎小安！"),
            ("你好，我叫小满。今天想聊什么？", "你好，今天想聊什么？"),
            ("小满在这里，欢迎小安！", "欢迎小安！"),
            ("欢迎小安，小满来啦！", "欢迎小安"),
            ("小满！", ""),
        ] {
            assert_eq!(clean(input, "小满"), output);
        }
    }
}
