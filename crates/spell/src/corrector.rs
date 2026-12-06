//! 다듬 교정기 돌리기. 원본 `dadeum_correct.py`(MIT)의 셈을 그대로 옮겼다.
//!
//! 1. 원문을 초안으로 두고 모델이 맞다고 보는 데까지 받아들이고, 다른 낱말이 나오면 거기서부터 한 낱말씩 새로 쓴다.
//!    새로 쓴 끝 두 낱말이 원문과 다시 맞으면 원문을 초안으로 다시 쓴다.
//! 2. 원문과 고친 글의 바뀐 곳마다, 그 하나만 고친 글의 점수 − 원문 점수가 `gating.json`의 기준(0.5) 이상인 것만 남긴다.
//! 3. 한글ㆍ영문 밖 글자를 건드리거나, 숫자를 바꾸거나, 빈칸 뺀 길이를 두 글자 이상 바꾸면 버린다.
//!    자모가 셋 이상 바뀌어 공개 글 낱말 목록(`known_words.bin`)에 없는 낱말이 되면 버린다.
//!
//! 자리는 모두 글자(char) 단위다.

use std::path::Path;

use candle_core::Tensor;
use tokenizers::Tokenizer;

use crate::bart::{self, Bart, argmax_rows};
use crate::diff::{Edit, changes};

const MAX_TOKENS: usize = 128;
const RESYNC: usize = 2;
const MAX_LENGTH_CHANGE: usize = 2;
const FAR_JAMO: usize = 3;
const PUNCTUATION: &str = ".,!?;:()[]{}<>〈〉《》「」『』\"'‘’“”·…-~";

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<candle_core::Error> for Error {
    fn from(e: candle_core::Error) -> Self {
        Self(format!("교정기 계산 실패: {e}"))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub struct Corrector {
    model: Bart,
    tok: Tokenizer,
    margin: f64,
    known: Vec<u32>,
    bos: u32,
    eos: u32,
    pad: u32,
    start: u32,
}

fn token_id(tok: &Tokenizer, s: &str) -> Result<u32> {
    tok.token_to_id(s)
        .ok_or_else(|| Error(format!("낱말표에 {s}가 없습니다")))
}

impl Corrector {
    /// 받은 폴더(`install::FILES`가 든 곳)에서 읽는다.
    pub fn load(dir: &Path) -> Result<Self> {
        let tok = Tokenizer::from_file(dir.join("tokenizer.json"))
            .map_err(|e| Error(format!("낱말표를 읽지 못했습니다: {e}")))?;
        let gating = std::fs::read_to_string(dir.join("gating.json"))
            .map_err(|e| Error(format!("gating.json: {e}")))?;
        let margin = serde_json::from_str::<serde_json::Value>(&gating)
            .ok()
            .and_then(|v| v["margin"].as_f64())
            .ok_or_else(|| Error("gating.json에 margin이 없습니다".into()))?;
        let bytes = std::fs::read(dir.join("known_words.bin"))
            .map_err(|e| Error(format!("known_words.bin: {e}")))?;
        let known = bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        let model = bart::load(&dir.join("model.safetensors"))?;
        Ok(Self {
            bos: token_id(&tok, "<s>")?,
            eos: token_id(&tok, "</s>")?,
            pad: token_id(&tok, "<pad>")?,
            // config.json decoder_start_token_id
            start: 1,
            model,
            tok,
            margin,
            known,
        })
    }

    fn tokens(&self, text: &str) -> Result<Vec<u32>> {
        Ok(self
            .tok
            .encode(text, false)
            .map_err(|e| Error(format!("낱말 나누기 실패: {e}")))?
            .get_ids()
            .to_vec())
    }

    fn encode(&self, text: &str) -> Result<Vec<u32>> {
        let mut ids = vec![self.bos];
        ids.extend(self.tokens(text)?.into_iter().take(MAX_TOKENS - 2));
        ids.push(self.eos);
        Ok(ids)
    }

    /// 앞 낱말들(`prefix`) 다음 자리마다 고른 낱말.
    fn predict(&self, enc: &Tensor, prefix: &[u32]) -> Result<Vec<u32>> {
        let dec: Vec<u32> = std::iter::once(self.start)
            .chain(prefix.iter().copied())
            .collect();
        Ok(argmax_rows(&self.model.logits(enc, &[dec])?.squeeze(0)?)?)
    }

    fn decode(&self, source: &[u32], enc: &Tensor) -> Result<Vec<u32>> {
        let mut draft = source.to_vec();
        let mut out: Vec<u32> = Vec::new();
        while out.len() < MAX_TOKENS {
            let proposal: Vec<u32> = out
                .iter()
                .copied()
                .chain(draft[out.len().min(draft.len())..].iter().copied())
                .collect();
            let predicted = self.predict(enc, &proposal[..proposal.len() - 1])?;
            let mut k = out.len();
            while k < proposal.len() && predicted[k] == proposal[k] {
                k += 1;
            }
            if k == proposal.len() {
                return Ok(proposal);
            }
            out = proposal[..k].to_vec();
            out.push(predicted[k]);
            loop {
                if *out.last().unwrap() == self.eos || out.len() >= MAX_TOKENS {
                    return Ok(out);
                }
                let tail = &out[out.len() - RESYNC.min(out.len())..];
                let at = (0..(source.len() + 1).saturating_sub(RESYNC))
                    .find(|&j| &source[j..j + RESYNC] == tail && j + RESYNC < source.len());
                if let Some(at) = at.filter(|_| tail.len() == RESYNC) {
                    draft = out
                        .iter()
                        .copied()
                        .chain(source[at + RESYNC..].iter().copied())
                        .collect();
                    break;
                }
                let next = *self.predict(enc, &out)?.last().unwrap();
                out.push(next);
            }
        }
        Ok(out)
    }

    /// 고친 글마다 원문 아래에서의 점수(낱말마다 log 확률의 합).
    fn scores(&self, enc: &Tensor, targets: &[Vec<u32>]) -> Result<Vec<f64>> {
        let width = targets.iter().map(Vec::len).max().unwrap_or(0);
        let dec: Vec<Vec<u32>> = targets
            .iter()
            .map(|t| {
                std::iter::once(self.start)
                    .chain(t[..t.len() - 1].iter().copied())
                    .chain(std::iter::repeat_n(self.pad, width - t.len()))
                    .collect()
            })
            .collect();
        let logp =
            candle_nn::ops::log_softmax(&self.model.logits(enc, &dec)?, candle_core::D::Minus1)?;
        let mut out = Vec::new();
        for (b, t) in targets.iter().enumerate() {
            let row = logp.get(b)?;
            let ids = Tensor::new(t.as_slice(), row.device())?.unsqueeze(1)?;
            let picked = row
                .narrow(0, 0, t.len())?
                .gather(&ids, 1)?
                .squeeze(1)?
                .to_vec1::<f32>()?;
            out.push(picked.iter().map(|x| *x as f64).sum());
        }
        Ok(out)
    }

    fn judged_whole(&self, text: &[char]) -> Result<Vec<(Edit, f64)>> {
        let s: String = text.iter().collect();
        let source = self.encode(&s)?;
        let enc = self.model.encode(&source)?;
        let ids = self.decode(&source, &enc)?;
        let output = self
            .tok
            .decode(&ids, true)
            .map_err(|e| Error(format!("글 되돌리기 실패: {e}")))?;
        let output: Vec<char> = output.trim().chars().collect();
        let edits = changes(text, &output);
        if edits.is_empty() {
            return Ok(Vec::new());
        }
        let mut targets = vec![source];
        for e in &edits {
            targets.push(
                self.encode(
                    &apply(text, std::slice::from_ref(e))
                        .iter()
                        .collect::<String>(),
                )?,
            );
        }
        let sc = self.scores(&enc, &targets)?;
        Ok(edits
            .into_iter()
            .zip(sc[1..].iter())
            .map(|(e, x)| (e, x - sc[0]))
            .collect())
    }

    /// 모델이 내놓은 모든 고침과 그 점수 차.
    pub fn judged(&self, text: &str) -> Result<Vec<(Edit, f64)>> {
        let chars: Vec<char> = text.chars().collect();
        if self.tokens(text)?.len() <= MAX_TOKENS - 2 {
            return self.judged_whole(&chars);
        }
        // 길면 문장마다(「.」「!」「?」 뒤 빈칸에서 끊는다). 한 문장도 길면 그 문장은 보지 않는다.
        let mut out = Vec::new();
        let mut start = 0;
        let mut ends: Vec<usize> = (1..chars.len())
            .filter(|&i| {
                chars[i].is_whitespace()
                    && !chars[i - 1].is_whitespace()
                    && ".!?".contains(chars[i - 1])
            })
            .collect();
        ends.push(chars.len());
        for end in ends {
            let sentence = &chars[start..end];
            if self.tokens(&sentence.iter().collect::<String>())?.len() <= MAX_TOKENS - 2 {
                out.extend(
                    self.judged_whole(sentence)?
                        .into_iter()
                        .map(|((s, e, n), x)| ((s + start, e + start, n), x)),
                );
            }
            start = end
                + chars[end..]
                    .iter()
                    .take_while(|c| c.is_whitespace())
                    .count();
        }
        Ok(out)
    }

    /// 기준과 막는 규칙을 통과한 고침들.
    pub fn edits(&self, text: &str) -> Result<Vec<Edit>> {
        let chars: Vec<char> = text.chars().collect();
        let mut kept: Vec<Edit> = self
            .judged(text)?
            .into_iter()
            .filter(|(e, x)| {
                *x >= self.margin && !guarded(&chars, e) && !invented(&chars, e, &self.known)
            })
            .map(|(e, _)| e)
            .collect();
        kept.sort();
        Ok(kept)
    }
}

pub fn apply(text: &[char], edits: &[Edit]) -> Vec<char> {
    let mut t = text.to_vec();
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by(|a, b| b.cmp(a));
    for (s, e, n) in sorted {
        t.splice(*s..*e, n.chars());
    }
    t
}

fn foreign(c: char) -> bool {
    !(c.is_ascii() || ('ㄱ'..='ㆎ').contains(&c) || ('가'..='힣').contains(&c) || c.is_whitespace())
}

fn digits(s: &[char]) -> Vec<char> {
    s.iter()
        .copied()
        .filter(|c| c.is_ascii_digit() || ('０'..='９').contains(c))
        .collect()
}

fn solid_len(s: &[char]) -> usize {
    s.iter().filter(|c| **c != ' ').count()
}

/// 막는 규칙: 한글ㆍ영문 밖 글자, 숫자 바뀜, 빈칸 뺀 길이 두 글자 이상 바뀜.
fn guarded(text: &[char], (s, e, new): &Edit) -> bool {
    let old = &text[*s..*e];
    let new: Vec<char> = new.chars().collect();
    if old.iter().chain(&new).any(|c| foreign(*c)) || digits(old) != digits(&new) {
        return true;
    }
    solid_len(&new).abs_diff(solid_len(old)) >= MAX_LENGTH_CHANGE
}

fn word_at(text: &[char], mut s: usize, mut e: usize) -> String {
    while s > 0 && text[s - 1] != ' ' {
        s -= 1;
    }
    while e < text.len() && text[e] != ' ' {
        e += 1;
    }
    let w: String = text[s..e].iter().collect();
    w.trim()
        .trim_matches(|c| PUNCTUATION.contains(c))
        .to_string()
}

fn jamo(s: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for c in s.chars() {
        let code = c as u32;
        if (0xAC00..0xAC00 + 11172).contains(&code) {
            let x = code - 0xAC00;
            out.push(x / (21 * 28));
            out.push(100 + x % (21 * 28) / 28);
            if !x.is_multiple_of(28) {
                out.push(200 + x % 28);
            }
        } else {
            out.push(code + 1000);
        }
    }
    out
}

fn jamo_distance(a: &str, b: &str) -> usize {
    let (x, y) = (jamo(a), jamo(b));
    let mut row: Vec<usize> = (0..=y.len()).collect();
    for (i, p) in x.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, q) in y.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(prev + usize::from(p != q));
            prev = cur;
        }
    }
    row[y.len()]
}

fn known(list: &[u32], word: &str) -> bool {
    list.binary_search(&crc32fast::hash(word.as_bytes()))
        .is_ok()
}

/// 자모가 셋 이상 바뀌어 낱말 목록에 없는 낱말을 만든 고침.
fn invented(text: &[char], (s, e, new): &Edit, list: &[u32]) -> bool {
    let old: String = text[*s..*e].iter().filter(|c| **c != ' ').collect();
    let added: String = new.chars().filter(|c| *c != ' ').collect();
    if old == added || jamo_distance(&old, &added) < FAR_JAMO {
        return false;
    }
    let fixed = apply(text, &[(*s, *e, new.clone())]);
    !known(list, &word_at(&fixed, *s, s + new.chars().count()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn guards() {
        let t = c("제3조에 따라 2명을 둔다");
        assert!(guarded(&t, &(1, 2, "4".into())), "숫자");
        assert!(guarded(&c("가나"), &(0, 1, "家".into())), "한자");
        assert!(guarded(&c("가나다라"), &(0, 1, "가나다".into())), "길이");
        assert!(!guarded(&c("지원할수"), &(3, 3, " ".into())));
    }

    #[test]
    fn words_and_jamo() {
        assert_eq!(word_at(&c("「이 조례」는 다음달 부터"), 9, 9), "다음달");
        assert_eq!(jamo_distance("알콜", "알코올"), 2);
        assert_eq!(jamo_distance("가", "가"), 0);
        assert_eq!(
            apply(
                &c("다음달 부터"),
                &[(2, 2, " ".into()), (3, 4, String::new())]
            )
            .iter()
            .collect::<String>(),
            "다음 달부터"
        );
    }
}
