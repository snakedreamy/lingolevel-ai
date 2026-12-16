//! Structured cloze prompts, model-output checks, and the original backup banks.
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const BLANK: &str = "{{blank}}";
const CONTEXTS: &[&str] = &[
    "morning or evening routines",
    "home tasks and shared responsibilities",
    "school, study, or workplace situations",
    "food preparation and meals",
    "transport, directions, or travel",
    "shopping and everyday services",
    "health, exercise, and useful habits",
    "technology, media, and communication",
    "plans, appointments, and local events",
    "weather, nature, and city life",
    "an everyday problem and its solution",
    "a decision, comparison, or simple opinion",
];

/// Ask for one lesson-level batch and send its avoid-list as generation context.
pub fn prompts(
    count: usize,
    level: &str,
    focus: &str,
    recent: &[String],
    seed: u64,
) -> (String, String) {
    let level_guide = match level {
        "kindergarten" => "ages 3-6; 3-6 words; concrete nouns and simple be/do sentences",
        "primary_low" => {
            "primary grades 1-3; 5-9 words; daily vocabulary and simple present/past tense"
        }
        "primary_high" => "primary grades 4-6; 8-14 words; conjunctions such as and, but, because",
        "junior" => {
            "junior high; about 1,500 common words; common tenses, modals and basic clauses"
        }
        "senior" => "senior high; Gaokao vocabulary; passive voice, relative and noun clauses",
        "college" => {
            "college CET-4/6; natural collocations, phrasal verbs and varied sentence patterns"
        }
        "ielts" => {
            "IELTS/TOEFL; precise academic vocabulary, nuanced collocations and complex clauses"
        }
        _ => "everyday English",
    };
    let focus_guide = match focus {
        "vocabulary" => {
            "Every card must have focusType \"vocabulary\". The answer must be a content word (noun, lexical verb, adjective or adverb) selected through meaning or a useful collocation. Do not use articles, pronouns, auxiliaries or conjunctions as blanks."
        }
        "grammar" => {
            "Every card must have focusType \"grammar\". Test a grammatical decision such as a verb form, tense marker, modal, preposition, conjunction, article or clause connector. Contrast the correct form with the likely wrong form."
        }
        _ => {
            "Mix both target types: about half vocabulary/collocation choices and half grammar/form choices. Set focusType accurately on each card."
        }
    };
    let offset = (seed % CONTEXTS.len() as u64) as usize;
    let context_plan = (0..count.min(CONTEXTS.len()))
        .map(|i| CONTEXTS[(offset + i) % CONTEXTS.len()])
        .collect::<Vec<_>>()
        .join("; ");
    let avoid = if recent.is_empty() {
        "(none)".to_owned()
    } else {
        recent
            .iter()
            .enumerate()
            .map(|(i, sentence)| format!("{}. {sentence}", i + 1))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let system = "You create high-quality English cloze exercises for Chinese learners. Return only one valid JSON object and no markdown. Every exercise must be natural, unambiguous and pedagogically useful.";
    let user = format!(
        r#"Create exactly {count} different English fill-in-the-blank cards.

Learner level: {level_guide}.
Practice focus: {focus_guide}.
Context plan: {context_plan}.

Requirements for every card:
- "sentence" is a natural English sentence containing the literal marker {{{{blank}}}} exactly once.
- "answer" is exactly one English word and completes the sentence unambiguously.
- "translation" is the complete Chinese translation without a blank.
- "phonetic" is the answer's IPA; "partOfSpeech" and "definition" are concise Chinese learning notes.
- "hint" helps recall the word but must not reveal its spelling.
- "grammarPoint" names the grammar/collocation; "structure" breaks down the sentence pattern; "explanation" explains in concise Simplified Chinese why the answer fits.
- "focusType" is exactly "vocabulary" or "grammar" and matches what the blank actually tests.
- "breakdown" contains 3-6 ordered chunks that together cover the entire completed sentence. Each "text" quotes exact consecutive words from this sentence; "role" names its specific job; "explanation" explains in Simplified Chinese what that exact chunk means and why it is placed there. Do not use vague labels without explaining the current sentence.
- "imitation.steps" contains 2-4 concrete replacement steps for making a learner's own sentence from this exact pattern. "imitation.example" is a new English example using the same pattern, with its Chinese "translation". "imitation.caution" gives one likely error and the corrected form.
- Vary subjects, sentence openings, tenses and contexts. Do not repeat a sentence or merely swap one noun.
- Use the context plan in order before reusing a context family. Do not put more than two cards in the same setting or sentence frame.
- Do not default to pets, colors, or "favorite things" as beginner content unless the requested language point requires it.
- Infer recurring topics and sentence frames from the avoid list. Do not reproduce them, closely paraphrase them, or merely swap one noun.
- Keep every teaching field concise. The goal is a usable lesson, not a long essay.

Avoid list:
{avoid}

Return this shape:
{{"cards":[{{"sentence":"... {{{{blank}}}} ...","translation":"...","answer":"...","phonetic":"/.../","partOfSpeech":"...","definition":"...","hint":"...","grammarPoint":"...","structure":"...","explanation":"...","focusType":"vocabulary","breakdown":[{{"text":"exact words","role":"具体作用","explanation":"这部分在本句中的含义和位置"}}],"imitation":{{"steps":["先保留……","再替换……"],"example":"A new sentence.","translation":"一个新句子。","caution":"常见错误 → 正确形式"}}}}]}}"#
    );
    (system.into(), user)
}

fn clean<'a>(value: &'a Value, default: &'a str) -> &'a str {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn sentence_key(s: &str) -> String {
    s.to_lowercase()
        .replace(BLANK, " ")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reconstruct the sentence used for cross-batch deduplication.
pub fn complete_sentence(card: &Value) -> String {
    clean(&card["sentence"], "").replacen(BLANK, clean(&card["answer"], ""), 1)
}

fn valid_word(answer: &str) -> bool {
    answer
        .split(['\'', '’', '-'])
        .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphabetic()))
}

/// Recover an omitted marker only at a whole word, matching JS ASCII word
/// boundaries. ASCII folding preserves byte offsets even next to smart quotes.
fn blank_sentence(sentence: &str, answer: &str) -> Option<String> {
    if sentence.contains(BLANK) {
        return (sentence.matches(BLANK).count() == 1).then(|| sentence.to_owned());
    }
    let lower = sentence.to_ascii_lowercase();
    let needle = answer.to_ascii_lowercase();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = sentence.as_bytes();
    for (start, _) in lower.match_indices(needle.as_str()) {
        let end = start + needle.len();
        if (start == 0 || !word(bytes[start - 1])) && (end == bytes.len() || !word(bytes[end])) {
            return Some(format!("{}{BLANK}{}", &sentence[..start], &sentence[end..]));
        }
    }
    None
}

fn breakdown(value: &Value, key: &str) -> Option<Vec<Value>> {
    let mut words = Vec::new();
    let mut chunks = Vec::new();
    for v in items(value).iter().take(6) {
        let text = clean(&v["text"], "");
        let role = clean(&v["role"], "");
        let explanation = clean(&v["explanation"], "");
        if !text.is_empty() && !role.is_empty() && !explanation.is_empty() {
            words.push(text);
            chunks.push(json!({"text":text,"role":role,"explanation":explanation}));
        }
    }
    (chunks.len() >= 3 && sentence_key(&words.join(" ")) == key).then_some(chunks)
}

fn imitation(value: &Value) -> Option<Value> {
    let steps: Vec<_> = items(&value["steps"])
        .iter()
        .map(|step| clean(step, ""))
        .filter(|step| !step.is_empty())
        .take(4)
        .collect();
    let example = clean(&value["example"], "");
    let translation = clean(&value["translation"], "");
    let caution = clean(&value["caution"], "");
    if steps.len() < 2 || example.is_empty() || translation.is_empty() || caution.is_empty() {
        return None;
    }
    Some(json!({"steps":steps,"example":example,"translation":translation,"caution":caution}))
}

/// Keep teaching-complete model cards with the requested exercise focus.
pub fn normalize_cards(value: &Value, focus: &str) -> Vec<Value> {
    let mut cards = Vec::new();
    let mut seen = HashSet::new();
    for v in items(&value["cards"]) {
        let raw = clean(&v["answer"], "");
        let answer = raw
            .strip_suffix(['.', '!', '?', ',', ';', ':'])
            .unwrap_or(raw);
        if !valid_word(answer) {
            continue;
        }
        let Some(sentence) = blank_sentence(clean(&v["sentence"], ""), answer) else {
            continue;
        };
        let key = sentence_key(&sentence.replacen(BLANK, answer, 1));
        if key.is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        let kind = match v["focusType"].as_str() {
            Some("grammar") => "grammar",
            Some("vocabulary") => "vocabulary",
            _ if focus == "grammar" => "grammar",
            _ => "vocabulary",
        };
        if focus != "mixed" && focus != kind {
            continue;
        }
        let Some(chunks) = breakdown(&v["breakdown"], &key) else {
            continue;
        };
        let Some(guide) = imitation(&v["imitation"]) else {
            continue;
        };
        let hint = format!("共 {} 个字母", answer.encode_utf16().count());
        cards.push(json!({
            "id": Uuid::new_v4().to_string(), "sentence": sentence, "answer": answer,
            "translation": clean(&v["translation"], "请结合英文句子理解句意。"),
            "phonetic": clean(&v["phonetic"], ""),
            "partOfSpeech": clean(&v["partOfSpeech"], "单词"),
            "definition": clean(&v["definition"], "结合句子理解词义"),
            "hint": clean(&v["hint"], &hint),
            "grammarPoint": clean(&v["grammarPoint"], "句子语境"),
            "structure": clean(&v["structure"], "结合主语、谓语和上下文判断"),
            "explanation": clean(&v["explanation"], "该词在语义和句子结构上都符合此处用法。"),
            "focusType": kind, "breakdown": chunks, "imitation": guide
        }));
    }
    cards
}

/// Prefer fresh cards and at most two per pattern. Relax history first; only
/// the final pass with a backup bank may also relax structural variety.
pub fn select_unique(
    generated: &[Value],
    fallback: &[Value],
    count: usize,
    recent: &[String],
) -> Vec<Value> {
    let history: HashSet<_> = recent.iter().map(|s| sentence_key(s)).collect();
    let mut seen = HashSet::new();
    let mut patterns = HashMap::new();
    let mut chosen = Vec::new();
    for phase in 0..3 {
        if phase == 2 && fallback.is_empty() {
            break;
        }
        let (first, second) = if phase == 2 {
            (fallback, generated)
        } else {
            (generated, fallback)
        };
        for card in first.iter().chain(second) {
            if chosen.len() == count {
                return chosen;
            }
            let key = sentence_key(&complete_sentence(card));
            if key.is_empty() || seen.contains(&key) || (phase == 0 && history.contains(&key)) {
                continue;
            }
            let pattern = sentence_key(&format!(
                "{} {}",
                clean(&card["grammarPoint"], ""),
                clean(&card["structure"], "")
            ));
            let used = patterns.entry(pattern).or_insert(0usize);
            if phase < 2 && *used >= 2 {
                continue;
            }
            *used += 1;
            seen.insert(key);
            chosen.push(card.clone());
        }
    }
    chosen
}

/// Rotate the level-matched bank without borrowing cards from another focus.
pub fn fallback_cards(level: &str, focus: &str, seed: u64) -> Vec<Value> {
    let bank = match level {
        "kindergarten" | "primary_low" => BEGINNER,
        "senior" | "college" | "ielts" => ADVANCED,
        _ => BASIC,
    };
    let mut cards: Vec<_> = bank
        .iter()
        .filter(|s| focus == "mixed" || s.focus == focus)
        .map(Seed::card)
        .collect();
    if !cards.is_empty() {
        let offset = (seed % cards.len() as u64) as usize;
        cards.rotate_left(offset);
    }
    cards
}

// Verified static fallback cloze bank with complete bilingual imitation pairs.
struct Seed {
    sentence: &'static str,
    translation: &'static str,
    answer: &'static str,
    phonetic: &'static str,
    pos: &'static str,
    meaning: &'static str,
    hint: &'static str,
    grammar: &'static str,
    structure: &'static str,
    explanation: &'static str,
    focus: &'static str,
    example: &'static str,
    translation_example: &'static str,
}

impl Seed {
    fn card(&self) -> Value {
        let (before, after) = self
            .sentence
            .split_once(BLANK)
            .expect("validated static cloze");
        let mut chunks = Vec::new();
        if !before.trim().is_empty() {
            chunks.push(json!({
                "text": before.trim(), "role": "答案前的语境",
                "explanation": "先确认这里已经给出的主语、动作状态或句子关系，它决定空格需要承担什么作用。"
            }));
        }
        chunks.push(json!({
            "text": self.answer, "role": format!("{} · 本题关键", self.pos),
            "explanation": format!("{}。{}", self.meaning, self.explanation)
        }));
        if !after.trim().is_empty() {
            chunks.push(json!({
                "text": after.trim(), "role": "答案后的信息",
                "explanation": "这一部分补充对象、状态、地点、时间或原因，用来反向验证答案是否同时符合语义和结构。"
            }));
        }
        json!({
            "id": Uuid::new_v4().to_string(), "sentence": self.sentence, "translation": self.translation,
            "answer": self.answer, "phonetic": self.phonetic, "partOfSpeech": self.pos,
            "definition": self.meaning, "hint": self.hint, "grammarPoint": self.grammar,
            "structure": self.structure, "explanation": self.explanation, "focusType": self.focus,
            "breakdown": chunks, "imitation": {
                "steps": [
                    format!("先保留骨架“{}”。", self.structure),
                    "把主语换成自己、家人或熟悉的人，并同步检查谓语形式。",
                    format!("再替换答案附近的动作、对象、地点或时间，最后按“{}”检查。", self.grammar)
                ],
                "example": self.example, "translation": self.translation_example,
                "caution": format!("不要只替换单词而忽略主谓一致、时态或固定搭配；写完后按“{}”复查。", self.grammar)
            }
        })
    }
}

const BEGINNER: &[Seed] = &[
    Seed {
        sentence: "The bus {{blank}} beside our school.",
        translation: "公交车停在我们学校旁边。",
        answer: "stops",
        phonetic: "/stɒps/",
        pos: "动词",
        meaning: "停下",
        hint: "表示车辆停止移动",
        grammar: "一般现在时",
        structure: "主语 + 动词 + 地点",
        explanation: "主语 the bus 是第三人称单数，因此 stop 要加 -s。",
        focus: "vocabulary",
        example: "The bus stops beside our library.",
        translation_example: "公交车停在我们图书馆旁边。",
    },
    Seed {
        sentence: "I {{blank}} milk every morning.",
        translation: "我每天早上喝牛奶。",
        answer: "drink",
        phonetic: "/drɪŋk/",
        pos: "动词",
        meaning: "喝",
        hint: "把液体送入口中",
        grammar: "一般现在时",
        structure: "主语 + 动词 + 宾语 + 时间",
        explanation: "every morning 表示习惯，主语 I 后使用动词原形。",
        focus: "vocabulary",
        example: "I drink juice every morning.",
        translation_example: "我每天早上喝果汁。",
    },
    Seed {
        sentence: "These apples {{blank}} red and sweet.",
        translation: "这些苹果又红又甜。",
        answer: "are",
        phonetic: "/ɑːr/",
        pos: "动词",
        meaning: "是",
        hint: "be 动词的复数形式",
        grammar: "主谓一致",
        structure: "复数主语 + be + 形容词",
        explanation: "These apples 是复数，所以 be 动词使用 are。",
        focus: "grammar",
        example: "These oranges are red and sweet.",
        translation_example: "这些橙子又红又甜。",
    },
    Seed {
        sentence: "My brother can {{blank}} very fast.",
        translation: "我哥哥能跑得很快。",
        answer: "run",
        phonetic: "/rʌn/",
        pos: "动词",
        meaning: "跑",
        hint: "用双脚快速移动",
        grammar: "情态动词 can",
        structure: "主语 + can + 动词原形 + 副词",
        explanation: "can 后必须接动词原形。",
        focus: "grammar",
        example: "My cousin can run very fast.",
        translation_example: "我表哥能跑得很快。",
    },
    Seed {
        sentence: "We {{blank}} a picture yesterday.",
        translation: "我们昨天画了一幅画。",
        answer: "drew",
        phonetic: "/druː/",
        pos: "动词",
        meaning: "画（draw 的过去式）",
        hint: "用笔创造图画",
        grammar: "一般过去时",
        structure: "主语 + 过去式 + 宾语 + 过去时间",
        explanation: "yesterday 表明动作发生在过去，draw 的过去式是 drew。",
        focus: "vocabulary",
        example: "We drew a picture last weekend.",
        translation_example: "我们上周末画了一幅画。",
    },
    Seed {
        sentence: "There {{blank}} a book on the desk.",
        translation: "桌子上有一本书。",
        answer: "is",
        phonetic: "/ɪz/",
        pos: "动词",
        meaning: "有；是",
        hint: "与单数名词搭配的 be 动词",
        grammar: "there be 句型",
        structure: "There + be + 名词 + 地点",
        explanation: "a book 是单数，因此使用 There is。",
        focus: "grammar",
        example: "There is a book on the shelf.",
        translation_example: "架子上有一本书。",
    },
    Seed {
        sentence: "Please {{blank}} your hands before lunch.",
        translation: "午饭前请洗手。",
        answer: "wash",
        phonetic: "/wɒʃ/",
        pos: "动词",
        meaning: "洗",
        hint: "用水清洁",
        grammar: "祈使句",
        structure: "Please + 动词原形 + 宾语",
        explanation: "祈使句用动词原形开头，wash hands 是常用搭配。",
        focus: "vocabulary",
        example: "Please wash your hands before dinner.",
        translation_example: "晚饭前请洗手。",
    },
    Seed {
        sentence: "She {{blank}} two yellow pencils.",
        translation: "她有两支黄色铅笔。",
        answer: "has",
        phonetic: "/hæz/",
        pos: "动词",
        meaning: "有",
        hint: "表示拥有",
        grammar: "第三人称单数",
        structure: "主语 + have/has + 宾语",
        explanation: "主语 she 是第三人称单数，have 要变为 has。",
        focus: "vocabulary",
        example: "She has two yellow notebooks.",
        translation_example: "她有两支黄色笔记本。",
    },
    Seed {
        sentence: "The baby is {{blank}} now.",
        translation: "宝宝现在正在睡觉。",
        answer: "sleeping",
        phonetic: "/ˈsliːpɪŋ/",
        pos: "动词",
        meaning: "正在睡觉",
        hint: "闭眼休息的动作正在发生",
        grammar: "现在进行时",
        structure: "主语 + be + 动词-ing",
        explanation: "is 与 sleeping 构成现在进行时，表示此刻正在发生。",
        focus: "vocabulary",
        example: "The puppy is sleeping now.",
        translation_example: "小狗现在正在睡觉。",
    },
    Seed {
        sentence: "I like tea, {{blank}} I do not like coffee.",
        translation: "我喜欢茶，但我不喜欢咖啡。",
        answer: "but",
        phonetic: "/bʌt/",
        pos: "连词",
        meaning: "但是",
        hint: "连接意思相反的两部分",
        grammar: "转折连词",
        structure: "分句 + but + 分句",
        explanation: "前后表达相反的喜好，因此用 but 表示转折。",
        focus: "grammar",
        example: "I like juice, but I do not like coffee.",
        translation_example: "我喜欢果汁，但我不喜欢咖啡。",
    },
    Seed {
        sentence: "Grandma {{blank}} us a story after dinner.",
        translation: "奶奶晚饭后给我们讲故事。",
        answer: "tells",
        phonetic: "/telz/",
        pos: "动词",
        meaning: "讲述",
        hint: "把故事说给别人听",
        grammar: "第三人称单数",
        structure: "主语 + 动词 + 人 + 事物 + 时间",
        explanation: "主语 Grandma 是第三人称单数，因此 tell 要加 -s。",
        focus: "vocabulary",
        example: "Grandpa tells us a joke after lunch.",
        translation_example: "爷爷午饭后给我们讲笑话。",
    },
    Seed {
        sentence: "They {{blank}} football after school.",
        translation: "他们放学后踢足球。",
        answer: "play",
        phonetic: "/pleɪ/",
        pos: "动词",
        meaning: "玩；进行（球类运动）",
        hint: "和 football 构成常用搭配",
        grammar: "一般现在时",
        structure: "主语 + 动词 + 运动 + 时间",
        explanation: "play football 是固定搭配，复数主语 they 后用原形。",
        focus: "vocabulary",
        example: "They play basketball after school.",
        translation_example: "他们放学后踢篮球。",
    },
    Seed {
        sentence: "The sun {{blank}} brightly today.",
        translation: "今天阳光灿烂。",
        answer: "shines",
        phonetic: "/ʃaɪnz/",
        pos: "动词",
        meaning: "照耀",
        hint: "太阳发出明亮的光",
        grammar: "一般现在时",
        structure: "单数主语 + 动词第三人称单数 + 副词",
        explanation: "主语 the sun 是第三人称单数，所以 shine 要加 -s。",
        focus: "vocabulary",
        example: "The moon shines brightly tonight.",
        translation_example: "今晚月光灿烂。",
    },
    Seed {
        sentence: "We {{blank}} to school by bus.",
        translation: "我们乘公交车去上学。",
        answer: "go",
        phonetic: "/ɡəʊ/",
        pos: "动词",
        meaning: "去",
        hint: "从一个地方前往另一个地方",
        grammar: "一般现在时",
        structure: "主语 + 动词 + 地点 + 方式",
        explanation: "主语 we 后使用动词原形，go to school 是常用表达。",
        focus: "vocabulary",
        example: "We go to the library by bus.",
        translation_example: "我们乘公交车去图书馆。",
    },
    Seed {
        sentence: "He is {{blank}} an orange.",
        translation: "他正在吃一个橙子。",
        answer: "eating",
        phonetic: "/ˈiːtɪŋ/",
        pos: "动词",
        meaning: "正在吃",
        hint: "把食物送入口中",
        grammar: "现在进行时",
        structure: "主语 + be + 动词-ing + 宾语",
        explanation: "is 与 eating 构成现在进行时，表示动作正在发生。",
        focus: "vocabulary",
        example: "He is eating a sandwich.",
        translation_example: "他正在吃一个三明治。",
    },
    Seed {
        sentence: "Can I {{blank}} the window?",
        translation: "我可以打开窗户吗？",
        answer: "open",
        phonetic: "/ˈəʊpən/",
        pos: "动词",
        meaning: "打开",
        hint: "让关闭的东西不再关闭",
        grammar: "情态动词 can",
        structure: "Can + 主语 + 动词原形 + 宾语",
        explanation: "can 后接动词原形，open the window 是自然搭配。",
        focus: "grammar",
        example: "Can I open the box?",
        translation_example: "我可以打开这个盒子吗？",
    },
    Seed {
        sentence: "This key {{blank}} the small door.",
        translation: "这把钥匙能打开那扇小门。",
        answer: "opens",
        phonetic: "/ˈəʊpənz/",
        pos: "动词",
        meaning: "打开",
        hint: "让关闭的东西可以进入",
        grammar: "第三人称单数",
        structure: "主语 + 动词 + 宾语",
        explanation: "主语 This key 是第三人称单数，因此 open 要加 -s。",
        focus: "vocabulary",
        example: "This key opens the small window.",
        translation_example: "这把钥匙能打开那扇小窗户。",
    },
    Seed {
        sentence: "A bird has two {{blank}}.",
        translation: "一只鸟有两只翅膀。",
        answer: "wings",
        phonetic: "/wɪŋz/",
        pos: "名词",
        meaning: "翅膀",
        hint: "鸟用它们飞翔",
        grammar: "可数名词复数",
        structure: "主语 + has + 数词 + 复数名词",
        explanation: "two 后接可数名词复数，所以使用 wings。",
        focus: "vocabulary",
        example: "A cat has four legs.",
        translation_example: "一只猫有四条腿。",
    },
    Seed {
        sentence: "Dad {{blank}} noodles for dinner.",
        translation: "爸爸晚餐煮了面条。",
        answer: "cooked",
        phonetic: "/kʊkt/",
        pos: "动词",
        meaning: "烹饪（过去式）",
        hint: "用热量制作食物",
        grammar: "一般过去时",
        structure: "主语 + 过去式 + 宾语 + 用餐时间",
        explanation: "晚餐已经完成，cook 的过去式是 cooked。",
        focus: "vocabulary",
        example: "Dad cooked soup for dinner.",
        translation_example: "爸爸晚餐煮了汤。",
    },
    Seed {
        sentence: "Please {{blank}} the door quietly.",
        translation: "请轻轻地关上门。",
        answer: "close",
        phonetic: "/kləʊz/",
        pos: "动词",
        meaning: "关闭",
        hint: "让门不再打开",
        grammar: "祈使句",
        structure: "Please + 动词原形 + 宾语 + 副词",
        explanation: "祈使句在 please 后使用动词原形。",
        focus: "vocabulary",
        example: "Please close the window quietly.",
        translation_example: "请轻轻地关上窗户。",
    },
];

const BASIC: &[Seed] = &[
    Seed {
        sentence: "I stayed at home {{blank}} it was raining.",
        translation: "因为下雨，我待在家里。",
        answer: "because",
        phonetic: "/bɪˈkɒz/",
        pos: "连词",
        meaning: "因为",
        hint: "引出事情发生的原因",
        grammar: "原因状语从句",
        structure: "主句 + because + 原因从句",
        explanation: "后半句解释待在家的原因，所以使用 because。",
        focus: "grammar",
        example: "I stayed at the library because it was raining.",
        translation_example: "因为下雨，我待在图书馆。",
    },
    Seed {
        sentence: "You should {{blank}} enough water after exercise.",
        translation: "运动后你应该喝足够的水。",
        answer: "drink",
        phonetic: "/drɪŋk/",
        pos: "动词",
        meaning: "喝",
        hint: "与 water 搭配的动作",
        grammar: "情态动词 should",
        structure: "主语 + should + 动词原形 + 宾语",
        explanation: "should 后接动词原形，drink water 是自然搭配。",
        focus: "grammar",
        example: "You should drink enough tea after exercise.",
        translation_example: "运动后你应该喝足够的茶。",
    },
    Seed {
        sentence: "She has {{blank}} this novel twice.",
        translation: "她已经读过这本小说两遍了。",
        answer: "read",
        phonetic: "/red/",
        pos: "动词",
        meaning: "读（过去分词）",
        hint: "完成阅读这一动作",
        grammar: "现在完成时",
        structure: "主语 + has + 过去分词 + 宾语",
        explanation: "has 后需要过去分词；read 的过去分词拼写不变，读音为 /red/。",
        focus: "vocabulary",
        example: "She has read this article twice.",
        translation_example: "她已经读过这篇文章两遍了。",
    },
    Seed {
        sentence: "The meeting was {{blank}} because of the storm.",
        translation: "会议因为暴风雨被取消了。",
        answer: "canceled",
        phonetic: "/ˈkænsəld/",
        pos: "动词",
        meaning: "取消",
        hint: "使原定活动不再举行",
        grammar: "一般过去时的被动语态",
        structure: "主语 + was + 过去分词 + 原因",
        explanation: "会议是被取消的，因此使用 was canceled。",
        focus: "grammar",
        example: "The match was canceled because of the storm.",
        translation_example: "比赛因为暴风雨被取消了。",
    },
    Seed {
        sentence: "This is the park {{blank}} we first met.",
        translation: "这就是我们第一次见面的公园。",
        answer: "where",
        phonetic: "/weə(r)/",
        pos: "关系副词",
        meaning: "在……的地方",
        hint: "指代前面的地点",
        grammar: "定语从句",
        structure: "地点名词 + where + 主语 + 动词",
        explanation: "先行词 park 是地点，从句缺少地点状语，所以用 where。",
        focus: "grammar",
        example: "This is the café where we first met.",
        translation_example: "这就是我们第一次见面的咖啡馆。",
    },
    Seed {
        sentence: "If you leave now, you {{blank}} catch the bus.",
        translation: "如果你现在出发，你就会赶上公交车。",
        answer: "will",
        phonetic: "/wɪl/",
        pos: "情态动词",
        meaning: "将会",
        hint: "表示条件成立后的结果",
        grammar: "第一条件句",
        structure: "If + 一般现在时，主句 + will + 动词原形",
        explanation: "真实可能的条件句中，主句常用 will 表示结果。",
        focus: "grammar",
        example: "If you leave now, you will catch the train.",
        translation_example: "如果你现在出发，你就会赶上火车。",
    },
    Seed {
        sentence: "Could you {{blank}} me how to use this app?",
        translation: "你能告诉我怎样使用这个应用吗？",
        answer: "show",
        phonetic: "/ʃəʊ/",
        pos: "动词",
        meaning: "展示；教",
        hint: "通过演示让人明白",
        grammar: "双宾语结构",
        structure: "show + 人 + how to do",
        explanation: "show someone how to do something 表示“教某人如何做某事”。",
        focus: "vocabulary",
        example: "Could you show me how to use this camera?",
        translation_example: "你能告诉我怎样使用这个相机吗？",
    },
    Seed {
        sentence: "Tom is interested {{blank}} learning about space.",
        translation: "汤姆对了解太空感兴趣。",
        answer: "in",
        phonetic: "/ɪn/",
        pos: "介词",
        meaning: "在；对于",
        hint: "与 interested 构成固定搭配",
        grammar: "形容词搭配",
        structure: "be interested in + 名词/动名词",
        explanation: "interested in 是固定搭配，后接 learning。",
        focus: "grammar",
        example: "Tom is interested in learning about history.",
        translation_example: "汤姆对了解历史感兴趣。",
    },
    Seed {
        sentence: "Neither answer {{blank}} completely correct.",
        translation: "两个答案都不完全正确。",
        answer: "is",
        phonetic: "/ɪz/",
        pos: "动词",
        meaning: "是",
        hint: "与 neither 搭配的 be 动词",
        grammar: "主谓一致",
        structure: "Neither + 单数名词 + 单数谓语",
        explanation: "neither 作主语时通常视为单数，因此使用 is。",
        focus: "grammar",
        example: "Neither option is completely safe.",
        translation_example: "两个选项都不完全安全。",
    },
    Seed {
        sentence: "The book was so interesting {{blank}} I finished it in one day.",
        translation: "这本书太有趣了，所以我一天就读完了。",
        answer: "that",
        phonetic: "/ðæt/",
        pos: "连词",
        meaning: "以至于",
        hint: "引出程度造成的结果",
        grammar: "结果状语从句",
        structure: "so + 形容词 + that + 结果",
        explanation: "so ... that ... 表示“如此……以至于……”。",
        focus: "grammar",
        example: "The podcast was so interesting that I finished it in one day.",
        translation_example: "这播客太有趣了，所以我一天就读完了。",
    },
    Seed {
        sentence: "I would rather walk {{blank}} take a crowded bus.",
        translation: "我宁愿走路也不愿坐拥挤的公交车。",
        answer: "than",
        phonetic: "/ðæn/",
        pos: "连词",
        meaning: "而不是",
        hint: "用于比较两种选择",
        grammar: "would rather 句型",
        structure: "would rather do A than do B",
        explanation: "would rather ... than ... 表示“宁愿……也不……”。",
        focus: "grammar",
        example: "I would rather walk than take a crowded train.",
        translation_example: "我宁愿走路也不愿坐拥挤的火车。",
    },
    Seed {
        sentence: "By the time we arrived, the film had {{blank}}.",
        translation: "我们到达时，电影已经开始了。",
        answer: "started",
        phonetic: "/ˈstɑːtɪd/",
        pos: "动词",
        meaning: "开始（过去分词）",
        hint: "在另一个过去动作前发生",
        grammar: "过去完成时",
        structure: "主语 + had + 过去分词",
        explanation: "电影开始发生在“到达”之前，所以使用 had started。",
        focus: "vocabulary",
        example: "By the time we arrived, the concert had started.",
        translation_example: "我们到达时，音乐会已经开始了。",
    },
    Seed {
        sentence: "{{blank}} I was studying, my phone rang.",
        translation: "我学习的时候，手机响了。",
        answer: "While",
        phonetic: "/waɪl/",
        pos: "连词",
        meaning: "当……时",
        hint: "连接同时发生的动作",
        grammar: "时间状语从句",
        structure: "While + 过去进行时，主句 + 一般过去时",
        explanation: "持续的学习动作被电话铃声打断，因此使用 while。",
        focus: "grammar",
        example: "While I was cooking, the doorbell rang.",
        translation_example: "我做饭的时候，门铃响了。",
    },
    Seed {
        sentence: "She practices daily so {{blank}} she can improve.",
        translation: "她每天练习，以便能够进步。",
        answer: "that",
        phonetic: "/ðæt/",
        pos: "连词",
        meaning: "以便",
        hint: "与 so 构成目的表达",
        grammar: "目的状语从句",
        structure: "主句 + so that + 目的从句",
        explanation: "so that 表示“以便”，引出练习的目的。",
        focus: "grammar",
        example: "He wakes up early so that he can exercise.",
        translation_example: "他每天早起，以便能够锻炼。",
    },
    Seed {
        sentence: "The homework must be {{blank}} before Friday.",
        translation: "作业必须在周五前完成。",
        answer: "finished",
        phonetic: "/ˈfɪnɪʃt/",
        pos: "动词",
        meaning: "完成（过去分词）",
        hint: "让任务全部做完",
        grammar: "情态动词的被动语态",
        structure: "主语 + must be + 过去分词",
        explanation: "作业是被完成的，所以使用 must be finished。",
        focus: "grammar",
        example: "The report must be finished before Monday.",
        translation_example: "报告必须在周一前完成。",
    },
    Seed {
        sentence: "He used to {{blank}} near the library.",
        translation: "他过去住在图书馆附近。",
        answer: "live",
        phonetic: "/lɪv/",
        pos: "动词",
        meaning: "居住",
        hint: "长期在某个地方生活",
        grammar: "used to 句型",
        structure: "主语 + used to + 动词原形 + 地点",
        explanation: "used to 后接动词原形，表示过去经常发生的状态。",
        focus: "grammar",
        example: "She used to live near the river.",
        translation_example: "她过去住在河边附近。",
    },
    Seed {
        sentence: "{{blank}} you hurry, you will miss the train.",
        translation: "除非你快一点，否则会错过火车。",
        answer: "Unless",
        phonetic: "/ənˈles/",
        pos: "连词",
        meaning: "除非",
        hint: "表示如果某个条件不成立",
        grammar: "条件状语从句",
        structure: "Unless + 一般现在时，主句 + will",
        explanation: "unless 相当于 if ... not，引出避免错过火车的条件。",
        focus: "grammar",
        example: "Unless you hurry, you will miss the flight.",
        translation_example: "除非你快一点，否则会错过航班。",
    },
    Seed {
        sentence: "The teacher asked {{blank}} we understood the rule.",
        translation: "老师问我们是否理解这条规则。",
        answer: "whether",
        phonetic: "/ˈweðə(r)/",
        pos: "连词",
        meaning: "是否",
        hint: "引出有两种可能的疑问",
        grammar: "宾语从句",
        structure: "动词 + whether + 陈述语序从句",
        explanation: "asked 后用 whether 引出“是否理解”的间接疑问。",
        focus: "grammar",
        example: "My friend asked whether we knew the address.",
        translation_example: "我朋友问我们是否知道那个地址。",
    },
    Seed {
        sentence: "Please read the question more {{blank}}.",
        translation: "请更仔细地阅读题目。",
        answer: "carefully",
        phonetic: "/ˈkeəfəli/",
        pos: "副词",
        meaning: "仔细地",
        hint: "以认真、避免错误的方式",
        grammar: "副词修饰动词",
        structure: "动词 + 宾语 + more + 副词",
        explanation: "read 是动词，需要用副词 carefully 描述阅读方式。",
        focus: "vocabulary",
        example: "Please read the instructions more carefully.",
        translation_example: "请更仔细地阅读说明。",
    },
    Seed {
        sentence: "Have you ever {{blank}} to Beijing?",
        translation: "你曾经去过北京吗？",
        answer: "been",
        phonetic: "/biːn/",
        pos: "动词",
        meaning: "去过（be 的过去分词）",
        hint: "表示曾有到访经历",
        grammar: "现在完成时",
        structure: "Have + 主语 + ever + 过去分词 + 地点",
        explanation: "have been to 表示“曾经去过某地”。",
        focus: "vocabulary",
        example: "Have you ever been to Shanghai?",
        translation_example: "你曾经去过上海吗？",
    },
];

const ADVANCED: &[Seed] = &[
    Seed {
        sentence: "The proposal deserves careful {{blank}} before we make a decision.",
        translation: "在作出决定前，这项提议值得仔细考虑。",
        answer: "consideration",
        phonetic: "/kənˌsɪdəˈreɪʃn/",
        pos: "名词",
        meaning: "考虑",
        hint: "认真思考某件事的过程",
        grammar: "名词搭配",
        structure: "deserve + 形容词 + 名词 + before 从句",
        explanation: "careful 修饰名词，consideration 与 proposal 构成自然搭配。",
        focus: "vocabulary",
        example: "The plan deserves careful consideration before we make a decision.",
        translation_example: "在作出决定前，这项计划值得仔细考虑。",
    },
    Seed {
        sentence: "Rarely {{blank}} we encounter such a convincing argument.",
        translation: "我们很少遇到如此有说服力的论点。",
        answer: "do",
        phonetic: "/duː/",
        pos: "助动词",
        meaning: "用于构成倒装",
        hint: "放在主语前帮助谓语倒装",
        grammar: "否定副词置首倒装",
        structure: "Rarely + 助动词 + 主语 + 动词原形",
        explanation: "Rarely 位于句首时，主句需要部分倒装，因此使用 do。",
        focus: "grammar",
        example: "Rarely do we witness such a rapid recovery.",
        translation_example: "我们很少目睹如此迅速的恢复。",
    },
    Seed {
        sentence: "The research highlights the need {{blank}} more inclusive policies.",
        translation: "这项研究强调了制定更具包容性政策的必要性。",
        answer: "for",
        phonetic: "/fɔː(r)/",
        pos: "介词",
        meaning: "对于；为了",
        hint: "与 need 构成固定搭配",
        grammar: "名词搭配",
        structure: "the need for + 名词",
        explanation: "the need for 是常见搭配，表示“对……的需要”。",
        focus: "grammar",
        example: "The report highlights the need for more inclusive policies.",
        translation_example: "这项报告强调了制定更具包容性政策的必要性。",
    },
    Seed {
        sentence: "Had I known the schedule, I would have {{blank}} earlier.",
        translation: "如果我知道日程安排，我就会更早到达。",
        answer: "arrived",
        phonetic: "/əˈraɪvd/",
        pos: "动词",
        meaning: "到达（过去分词）",
        hint: "到达某个地点",
        grammar: "虚拟条件句倒装",
        structure: "Had + 主语 + 过去分词，主语 + would have + 过去分词",
        explanation: "would have 后接过去分词，表达与过去事实相反的结果。",
        focus: "grammar",
        example: "Had she seen the message, she would have replied earlier.",
        translation_example: "如果她看到了消息，她就会更早回复。",
    },
    Seed {
        sentence: "Her explanation was clear, concise, and highly {{blank}}.",
        translation: "她的解释清晰、简洁，而且非常有说服力。",
        answer: "persuasive",
        phonetic: "/pəˈsweɪsɪv/",
        pos: "形容词",
        meaning: "有说服力的",
        hint: "能够使别人相信或行动",
        grammar: "平行结构",
        structure: "形容词 + 形容词 + and + 副词 + 形容词",
        explanation: "并列成分应保持词性一致，这里需要形容词 persuasive。",
        focus: "vocabulary",
        example: "His presentation was structured, practical, and highly persuasive.",
        translation_example: "他的演示条理清晰、注重实用，而且非常有说服力。",
    },
    Seed {
        sentence: "No sooner had the train left {{blank}} it began to snow.",
        translation: "火车刚离开，天就开始下雪了。",
        answer: "than",
        phonetic: "/ðæn/",
        pos: "连词",
        meaning: "就；比",
        hint: "连接两个紧接发生的动作",
        grammar: "No sooner...than",
        structure: "No sooner + 过去完成时 + than + 一般过去时",
        explanation: "No sooner ... than ... 是固定句型，表示“一……就……”。",
        focus: "grammar",
        example: "No sooner had the flight left than it began to snow.",
        translation_example: "航班刚离开，天就开始下雪了。",
    },
    Seed {
        sentence: "The policy may have unintended {{blank}} for small businesses.",
        translation: "这项政策可能会给小企业带来意想不到的后果。",
        answer: "consequences",
        phonetic: "/ˈkɒnsɪkwənsɪz/",
        pos: "名词",
        meaning: "后果",
        hint: "某个行动产生的结果",
        grammar: "词汇搭配",
        structure: "unintended + consequences + for",
        explanation: "unintended consequences 是高频搭配，常指未预料到的结果。",
        focus: "vocabulary",
        example: "The delay may have serious consequences for local commuters.",
        translation_example: "这次延误可能会给当地通勤者带来严重后果。",
    },
    Seed {
        sentence: "What matters is not speed but {{blank}}.",
        translation: "重要的不是速度，而是准确性。",
        answer: "accuracy",
        phonetic: "/ˈækjərəsi/",
        pos: "名词",
        meaning: "准确性",
        hint: "正确且没有错误的程度",
        grammar: "not...but... 平行结构",
        structure: "not + 名词 + but + 名词",
        explanation: "but 后需用与 speed 平行的名词，accuracy 符合语义。",
        focus: "vocabulary",
        example: "What matters is not quantity but quality.",
        translation_example: "重要的不是数量，而是质量。",
    },
    Seed {
        sentence: "The evidence is insufficient to {{blank}} such a broad conclusion.",
        translation: "这些证据不足以支持如此宽泛的结论。",
        answer: "support",
        phonetic: "/səˈpɔːt/",
        pos: "动词",
        meaning: "支持；证实",
        hint: "为观点提供依据",
        grammar: "形容词 + 不定式",
        structure: "be insufficient + to + 动词原形",
        explanation: "to 后接动词原形；support a conclusion 表示“支持结论”。",
        focus: "grammar",
        example: "The budget is insufficient to cover the additional equipment.",
        translation_example: "预算不足以支付额外的设备费用。",
    },
    Seed {
        sentence: "Not only did she identify the problem, but she also {{blank}} a solution.",
        translation: "她不仅指出了问题，还提出了解决方案。",
        answer: "proposed",
        phonetic: "/prəˈpəʊzd/",
        pos: "动词",
        meaning: "提出",
        hint: "把计划或想法正式说出",
        grammar: "not only...but also",
        structure: "Not only 倒装分句 + but also 正常语序分句",
        explanation: "第二个分句保持一般过去时，用 proposed 与 did identify 呼应。",
        focus: "vocabulary",
        example: "Not only did they test the prototype, but they also refined the design.",
        translation_example: "他们不仅测试了原型，还完善了设计。",
    },
    Seed {
        sentence: "Digital literacy is increasingly {{blank}} as an essential workplace skill.",
        translation: "数字素养越来越被视为一项必备的职场技能。",
        answer: "regarded",
        phonetic: "/rɪˈɡɑːdɪd/",
        pos: "动词",
        meaning: "视为",
        hint: "以某种方式看待",
        grammar: "被动语态搭配",
        structure: "be regarded as + 名词",
        explanation: "be regarded as 是固定被动搭配，表示“被视为”。",
        focus: "grammar",
        example: "Critical thinking is widely regarded as a core academic skill.",
        translation_example: "批判性思维被广泛视为一项核心学术能力。",
    },
    Seed {
        sentence: "Although the task was demanding, the team remained {{blank}} to its goal.",
        translation: "尽管任务艰巨，团队仍然致力于自己的目标。",
        answer: "committed",
        phonetic: "/kəˈmɪtɪd/",
        pos: "形容词",
        meaning: "坚定投入的",
        hint: "愿意长期付出努力",
        grammar: "形容词搭配",
        structure: "remain committed to + 名词",
        explanation: "committed to 表示“致力于”，remain 后接形容词作表语。",
        focus: "vocabulary",
        example: "Although the schedule was tight, the researchers remained committed to quality.",
        translation_example: "尽管日程紧张，研究人员仍然坚持保证质量。",
    },
    Seed {
        sentence: "{{blank}} limited resources, the project delivered meaningful results.",
        translation: "尽管资源有限，该项目仍取得了有意义的成果。",
        answer: "Despite",
        phonetic: "/dɪˈspaɪt/",
        pos: "介词",
        meaning: "尽管",
        hint: "表示让步关系",
        grammar: "介词引导让步",
        structure: "Despite + 名词短语，主句",
        explanation: "despite 后直接接名词短语，不需要再加 of。",
        focus: "grammar",
        example: "Despite limited resources, the team delivered meaningful results.",
        translation_example: "尽管资源有限，该团队仍取得了有意义的成果。",
    },
    Seed {
        sentence: "The decline was largely {{blank}} to changing consumer habits.",
        translation: "这一下降主要归因于消费者习惯的变化。",
        answer: "attributable",
        phonetic: "/əˈtrɪbjətəbl/",
        pos: "形容词",
        meaning: "可归因于",
        hint: "能够由某个原因解释",
        grammar: "形容词搭配",
        structure: "be attributable to + 名词",
        explanation: "attributable to 是固定搭配，表示“可归因于”。",
        focus: "vocabulary",
        example: "The improvement was largely attributable to regular practice.",
        translation_example: "这一进步主要归功于规律的练习。",
    },
    Seed {
        sentence: "Excessive regulation may {{blank}} innovation.",
        translation: "过度监管可能会削弱创新。",
        answer: "undermine",
        phonetic: "/ˌʌndəˈmaɪn/",
        pos: "动词",
        meaning: "逐渐削弱",
        hint: "使某事变得不那么有效",
        grammar: "情态动词后接原形",
        structure: "主语 + may + 动词原形 + 宾语",
        explanation: "may 后使用动词原形，undermine innovation 是自然搭配。",
        focus: "grammar",
        example: "Chronic sleep deprivation may undermine concentration.",
        translation_example: "长期睡眠不足可能会削弱注意力。",
    },
    Seed {
        sentence: "The report, {{blank}} was published yesterday, challenges that assumption.",
        translation: "昨天发布的报告对这一假设提出了质疑。",
        answer: "which",
        phonetic: "/wɪtʃ/",
        pos: "关系代词",
        meaning: "……的那个",
        hint: "指代前面的事物并引出补充信息",
        grammar: "非限制性定语从句",
        structure: "名词，which + 谓语，主句",
        explanation: "逗号后的从句补充说明 report，因此用 which。",
        focus: "grammar",
        example: "The report, which was published last weekend, challenges that assumption.",
        translation_example: "上周末发布的报告对这一假设提出了质疑。",
    },
    Seed {
        sentence: "{{blank}} completed the survey, participants received a short report.",
        translation: "完成调查后，参与者收到了一份简短报告。",
        answer: "Having",
        phonetic: "/ˈhævɪŋ/",
        pos: "助动词",
        meaning: "已经",
        hint: "表示一个动作先于主句动作完成",
        grammar: "完成式分词",
        structure: "Having + 过去分词，主句",
        explanation: "调查先完成，随后收到报告，因此使用 Having completed。",
        focus: "grammar",
        example: "Having reviewed the data, the committee approved the plan.",
        translation_example: "审阅数据后，委员会批准了该计划。",
    },
    Seed {
        sentence: "Urban incomes rose, {{blank}} rural wages remained stable.",
        translation: "城市收入上升，而农村工资保持稳定。",
        answer: "whereas",
        phonetic: "/ˌweərˈæz/",
        pos: "连词",
        meaning: "然而；而",
        hint: "对比两个不同事实",
        grammar: "对比从句",
        structure: "分句 + whereas + 分句",
        explanation: "前后数据形成鲜明对比，因此使用 whereas。",
        focus: "grammar",
        example: "Online sales surged, whereas store traffic remained flat.",
        translation_example: "线上销量激增，而门店客流保持平稳。",
    },
    Seed {
        sentence: "The rule applies {{blank}} of a candidate's background.",
        translation: "无论候选人的背景如何，这条规则都适用。",
        answer: "regardless",
        phonetic: "/rɪˈɡɑːdləs/",
        pos: "副词",
        meaning: "不考虑；不管",
        hint: "表示条件不会改变结果",
        grammar: "固定搭配",
        structure: "apply regardless of + 名词",
        explanation: "regardless of 是固定搭配，表示“不管……”。",
        focus: "vocabulary",
        example: "The fee applies regardless of the order size.",
        translation_example: "无论订单大小如何，该费用都适用。",
    },
    Seed {
        sentence: "Should demand {{blank}}, the company will expand production.",
        translation: "如果需求增加，公司将扩大生产。",
        answer: "increase",
        phonetic: "/ɪnˈkriːs/",
        pos: "动词",
        meaning: "增加",
        hint: "数量或程度变得更大",
        grammar: "虚拟条件句倒装",
        structure: "Should + 主语 + 动词原形，主句",
        explanation: "省略 if 的条件倒装中，should 后接动词原形。",
        focus: "grammar",
        example: "Should demand increase, the school will expand production.",
        translation_example: "如果需求增加，学校将扩大生产。",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        json!({"cards":[{
            "sentence":"I DO this.", "answer":"do.", "focusType":"grammar",
            "breakdown":[
                {"text":"I","role":"主语","explanation":"主体"},
                {"text":"do","role":"动词","explanation":"动作"},
                {"text":"this","role":"宾语","explanation":"对象"}
            ],
            "imitation":{"steps":["A","B"],"example":"We do this.","translation":"我们做这件事。","caution":"C"}
        }]})
    }

    #[test]
    fn only_complete_teaching_fields_and_correct_focus_survive() {
        let mut v = fixture();
        let cards = normalize_cards(&v, "grammar");
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0]["sentence"], "I {{blank}} this.");
        assert_eq!(complete_sentence(&cards[0]), "I do this.");
        assert!(normalize_cards(&v, "vocabulary").is_empty());
        v["cards"][0]["breakdown"][1]["text"] = json!("did");
        assert!(normalize_cards(&v, "mixed").is_empty());
        let mut v = fixture();
        v["cards"][0]["imitation"]["steps"] = json!(["one"]);
        assert!(normalize_cards(&v, "mixed").is_empty());
    }

    #[test]
    fn one_word_and_one_marker() {
        assert!(valid_word("can't") && valid_word("doesn’t") && valid_word("well-known"));
        assert!(!valid_word("ice cream") && !valid_word("foo-") && !valid_word("a--b"));
        assert_eq!(
            blank_sentence("undo do", "do").as_deref(),
            Some("undo {{blank}}")
        );
        assert!(blank_sentence("undo", "do").is_none());
        assert!(blank_sentence("{{blank}} {{blank}}", "do").is_none());
    }

    #[test]
    fn all_levels_keep_original_banks_and_rotate_after_filtering() {
        for (level, grammar) in [
            ("kindergarten", 5),
            ("primary_low", 5),
            ("primary_high", 15),
            ("junior", 15),
            ("senior", 12),
            ("college", 12),
            ("ielts", 12),
        ] {
            for (focus, n) in [
                ("mixed", 20),
                ("grammar", grammar),
                ("vocabulary", 20 - grammar),
            ] {
                let cards = fallback_cards(level, focus, 0);
                assert_eq!(cards.len(), n);
                assert!(
                    cards
                        .iter()
                        .all(|c| focus == "mixed" || c["focusType"] == focus)
                );
                assert!(cards.iter().all(
                    |c| c["sentence"].as_str().unwrap().matches(BLANK).count() == 1
                        && !c["imitation"]["example"].as_str().unwrap().is_empty()
                        && !c["imitation"]["translation"].as_str().unwrap().is_empty()
                ));
                let rotated = fallback_cards(level, focus, 1);
                assert_eq!(cards[1]["sentence"], rotated[0]["sentence"]);
                assert_ne!(cards[1]["id"], rotated[0]["id"]);
                let recent: Vec<_> = cards.iter().map(complete_sentence).collect();
                assert_eq!(select_unique(&[], &cards, 20, &recent).len(), n);
            }
        }
    }

    #[test]
    fn prefer_fresh_sentences_then_relax_history_before_patterns() {
        let mut cards = fallback_cards("junior", "mixed", 0);
        for c in &mut cards {
            c["grammarPoint"] = json!("same");
            c["structure"] = json!("same");
        }
        let recent = [complete_sentence(&cards[0])];
        let generated = select_unique(&cards, &[], 4, &recent);
        assert_eq!(generated.as_slice(), &cards[1..3]);
        let selected = select_unique(&cards, &cards, 4, &recent);
        assert_eq!(selected.len(), 4);
        assert_eq!(selected[0], cards[1]);
        assert_eq!(selected[1], cards[2]);
        assert_eq!(selected[2], cards[0]);
        assert_eq!(selected[3], cards[3]);
    }

    #[test]
    fn prompt_rotates_contexts_and_preserves_the_literal_json_shape() {
        let (_, prompt) = prompts(3, "college", "grammar", &["Seen".into()], 11);
        assert!(prompt.contains("1. Seen"));
        assert!(
            prompt
                .contains("a decision, comparison, or simple opinion; morning or evening routines")
        );
        let shape = prompt.split("Return this shape:\n").nth(1).unwrap();
        let parsed: Value = serde_json::from_str(shape).unwrap();
        assert_eq!(parsed["cards"][0]["sentence"], "... {{blank}} ...");
    }
}
