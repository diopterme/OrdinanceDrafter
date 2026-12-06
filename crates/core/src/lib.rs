//! 조례안 생성기 핵심: 데이터 모델, 번호·상태 계산, 편집 조작, 작업 파일.

pub mod addenda;
pub mod amend;
pub mod annex_text;
pub mod bill;
pub mod check;
pub mod compare;
#[cfg(test)]
mod compare_tests;
pub mod date;
pub mod file;
pub mod history;
pub mod import;
pub mod label;
pub mod layout;
pub mod model;
pub mod notice;
pub mod numbering;
pub mod old_addenda;
pub mod ops;
#[cfg(test)]
mod ordinance_tests;
pub mod other_law;
pub mod rules;
pub mod status;
pub mod textmode;
#[cfg(test)]
mod textmode_tests;
