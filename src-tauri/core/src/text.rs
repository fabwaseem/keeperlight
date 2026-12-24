// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! File-name templates, caption variables and code replacements.
use crate::error::{Error, Result};
use crate::probe::Shot;
use chrono::{DateTime, Datelike, Timelike};
use std::collections::HashMap;

pub struct Context<'a> {
    pub shot: &'a Shot,
    /// File name without extension.
    pub stem: &'a str,
    pub seq: u32,
    pub job: &'a str,
}

fn token(name: &str, c: &Context) -> Option<String> {
    let (name, width) = match name.split_once(':') {
        Some((n, w)) => (n, w.parse::<usize>().ok().filter(|w| *w <= 9)?),
        None => (name, 0),
    };
    let t = c.shot.taken.and_then(DateTime::from_timestamp_millis);
    let d = |f: &dyn Fn(DateTime<chrono::Utc>) -> String| Some(t.map(f).unwrap_or_else(|| "undated".into()));
    match name {
        "yyyy" => d(&|t| format!("{:04}", t.year())),
        "yy" => d(&|t| format!("{:02}", t.year() % 100)),
        "mm" => d(&|t| format!("{:02}", t.month())),
        "dd" => d(&|t| format!("{:02}", t.day())),
        "hh" => d(&|t| format!("{:02}", t.hour())),
        "mi" => d(&|t| format!("{:02}", t.minute())),
        "ss" => d(&|t| format!("{:02}", t.second())),
        "date" => d(&|t| t.format("%Y-%m-%d").to_string()),
        "time" => d(&|t| t.format("%H:%M").to_string()),
        "seq" => Some(format!("{:0w$}", c.seq, w = width.max(1))),
        "name" => Some(c.stem.to_string()),
        "num" => {
            let n: String = c.stem.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
            Some(if n.is_empty() { c.stem.to_string() } else { n })
        }
        "camera" => Some(c.shot.model.clone().unwrap_or_else(|| "camera".into())),
        "lens" => Some(c.shot.lens.clone().unwrap_or_else(|| "lens".into())),
        "iso" => Some(c.shot.iso.map(|i| i.to_string()).unwrap_or_default()),
        "job" => Some(c.job.to_string()),
        _ => None,
    }
}

/// Replaces `{tokens}`. Unknown ones are an error so a typo never ends up in 3,000 names.
pub fn expand(template: &str, c: &Context) -> Result<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out += &rest[..i];
        let Some(j) = rest[i..].find('}') else {
            return Err(Error::invalid(format!("The template \"{template}\" has a {{ without a matching }}.")));
        };
        let name = &rest[i + 1..i + j];
        out += &token(name, c).ok_or_else(|| {
            Error::invalid(format!("{{{name}}} is not a known variable. Pick one from the list next to the template."))
        })?;
        rest = &rest[i + j + 1..];
    }
    Ok(out + rest)
}

/// Makes one path component that Windows accepts.
pub fn safe_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    let s: String = s.trim().trim_end_matches(['.', ' ']).chars().take(120).collect();
    let base = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str())
        || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.as_bytes()[3].is_ascii_digit());
    if s.is_empty() || reserved { format!("_{s}") } else { s }
}

/// A folder template may hold `/`; every part is cleaned on its own, so `..` cannot escape.
pub fn safe_folder(s: &str) -> std::path::PathBuf {
    s.split(['/', '\\']).filter(|p| !p.trim().is_empty() && !p.trim().chars().all(|c| c == '.')).map(safe_name).collect()
}

pub type Codes = HashMap<String, Vec<String>>;

/// Tab-separated list: code, replacement, optional alternatives. The format photo desks already share.
pub fn parse_codes(text: &str) -> Codes {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .filter_map(|l| {
            let mut p = l.split('\t').map(str::trim);
            let code = p.next().filter(|c| !c.is_empty())?.to_lowercase();
            let v: Vec<String> = p.filter(|s| !s.is_empty()).map(String::from).collect();
            (!v.is_empty()).then_some((code, v))
        })
        .collect()
}

/// `\h10\` becomes the first replacement for h10, `\h10#2\` the second. Unknown codes stay visible.
pub fn replace_codes(s: &str, codes: &Codes) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('\\') {
        out += &rest[..i];
        let after = &rest[i + 1..];
        let hit = after.find('\\').filter(|j| *j > 0 && *j < 40).and_then(|j| {
            let (code, n) = after[..j].rsplit_once('#').and_then(|(c, n)| Some((c, n.parse::<usize>().ok()?))).unwrap_or((&after[..j], 1));
            Some((codes.get(&code.to_lowercase())?.get(n.checked_sub(1)?)?, j))
        });
        match hit {
            Some((v, j)) => {
                out += v;
                rest = &after[j + 1..];
            }
            None => {
                out.push('\\');
                rest = after;
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot() -> Shot {
        Shot { taken: Some(1_781_964_191_250), model: Some("Nikon Z 8".into()), ..Default::default() }
    }

    #[test]
    fn expands_names() {
        let s = shot();
        let c = Context { shot: &s, stem: "DSC_0042", seq: 7, job: "Miller" };
        assert_eq!(expand("{yyyy}{mm}{dd}_{job}_{seq:4}", &c).unwrap(), "20260620_Miller_0007");
        assert_eq!(expand("{hh}{mi}{ss}-{num}-{camera}", &c).unwrap(), "140311-0042-Nikon Z 8");
        assert!(expand("{yyy}", &c).is_err());
        assert!(expand("{yyyy", &c).is_err());
        let n = Shot::default();
        assert_eq!(expand("{date}", &Context { shot: &n, stem: "a", seq: 1, job: "" }).unwrap(), "undated");
    }

    #[test]
    fn names_are_safe_on_windows() {
        assert_eq!(safe_name("a/b:c?"), "a-b-c-");
        assert_eq!(safe_name("NUL"), "_NUL");
        assert_eq!(safe_name("com1.txt"), "_com1.txt");
        assert_eq!(safe_name(" x. "), "x");
        assert_eq!(safe_name(""), "_");
        assert_eq!(safe_folder("../..\\2026/ Miller "), std::path::PathBuf::from("2026").join("Miller"));
    }

    #[test]
    fn codes_replace_and_unknown_ones_stay() {
        let c = parse_codes("\u{feff}h10\tLena Ortiz (10)\tOrtiz\nA7\tSam Reed\n// note\tx\nempty\t\n");
        assert_eq!(c.len(), 2);
        assert_eq!(replace_codes("\\h10\\ passes to \\a7\\", &c), "Lena Ortiz (10) passes to Sam Reed");
        assert_eq!(replace_codes("\\H10#2\\ scores", &c), "Ortiz scores");
        assert_eq!(replace_codes("\\zz\\ and \\h10\\", &c), "\\zz\\ and Lena Ortiz (10)");
        assert_eq!(replace_codes("C:\\x \\h10#9\\", &c), "C:\\x \\h10#9\\");
    }
}
