//! 맞춤법 검사(나중에 고민 1번, 사용자 고름 2026-11-29: 다듬 + 약칭 거름, 처음엔 깔지 않음).
//! 검토 `notes/later-tools-plan.html` 1절. 다듬: https://huggingface.co/onelastkissforme/dadeum-gec-base (CC BY-SA 4.0).

pub mod bart;
pub mod check;
pub mod corrector;
pub mod diff;
pub mod install;
