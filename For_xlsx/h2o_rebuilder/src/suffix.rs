use super::{Files, cells, string};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use std::collections::HashMap;

pub struct Suffixes {
    forms: HashMap<String, String>,
    pattern: Regex,
    pause: Regex,
    stretch: Regex,
    // Keyed by the actual source column, including fallback to TL.
    lines: HashMap<String, HashMap<String, String>>,
}

impl Suffixes {
    pub fn load(files: &Files) -> Result<Self> {
        let mut forms: HashMap<String, String> =
            serde_json::from_str(string(files, "suffixes.json")?)?;
        if files.contains_key("special_forms.json") {
            let extra: HashMap<String, String> =
                serde_json::from_str(string(files, "special_forms.json")?)?;
            for (key, v) in extra {
                ensure!(!forms.contains_key(&key), "Repeated suffix form: {key}");
                forms.insert(key, v);
            }
        }
        let mut rules = Self::new(forms)?;
        if files.contains_key("suffix_lines.md") {
            rules.read_lines(files, string(files, "suffix_lines.md")?)?;
        }
        Ok(rules)
    }
    fn new(forms: HashMap<String, String>) -> Result<Self> {
        ensure!(
            !forms.is_empty()
                && forms
                    .iter()
                    .all(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty()),
            "Empty suffix form"
        );
        let mut keys: Vec<_> = forms.keys().collect();
        keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
        let choices = keys
            .iter()
            .map(|s| regex::escape(s))
            .collect::<Vec<_>>()
            .join("|");
        Ok(Self {
            forms,
            lines: HashMap::new(),
            pattern: Regex::new(&format!(r"\b(?:{choices})\b"))?,
            pause: Regex::new(
                r"\b(Такума|Коичи|Хиросэ|Юи|Хаями|Хамаджи|Хотару|Хината|Отоха|Юкиджи)(~?\.{2,}) *-?(?:сан|кун|чан|сама)(?:-а)*\b(~?\.{2,}|[?!.~,])?",
            )?,
            stretch: Regex::new(
                r"\b(Хаями|Юи|Хината|Хотару|Отоха|Пуру|Хиросэ|Такума|Маки|Таку|Коичи)-(?:ча[-~а]+н|са[-~а]+н|ку[-~у]+н|ти~н|бо-о-о-оу|сама(?:-а)+|сама~а)\b",
            )?,
        })
    }
    fn read_lines(&mut self, files: &Files, md: &str) -> Result<()> {
        let mut rows = md.lines().filter(|l| l.starts_with('|')).map(cells);
        let header = rows.next().context("Missing suffix_lines header")??;
        ensure!(
            header.len() == 5 && header[0] == "ID" && header[1] == "Слой",
            "Bad suffix_lines header"
        );
        let sep = rows.next().context("Missing suffix_lines separator")??;
        ensure!(
            sep.len() == 5 && sep.iter().all(|s| s.starts_with("---")),
            "Bad suffix_lines separator"
        );
        let mut tables = HashMap::new();
        for row in rows {
            let c = row?;
            ensure!(
                c.len() == 5 && !c[3].trim().is_empty() && !c[2].trim().is_empty(),
                "Bad suffix_lines row: {c:?}"
            );
            let (id, col) = (&c[0], &c[1]);
            let (scene, number) = id.split_once(':').context("Invalid suffix_lines ID")?;
            let i = number.parse::<usize>()?;
            ensure!(
                i > 0
                    && number == format!("{i:04}")
                    && matches!(col.as_str(), "TL" | "TLC" | "Edit" | "TLE"),
                "Bad suffix_lines key: {id} {col}"
            );
            let table = tables.entry(scene.to_string()).or_insert_with(Vec::new);
            if table.is_empty() {
                *table = string(files, &format!("tables/{scene}.md"))?
                    .lines()
                    .filter(|s| s.starts_with('|'))
                    .collect();
            }
            let h = cells(table.first().context("Empty table")?)?;
            let idx = h
                .iter()
                .position(|s| s == col)
                .with_context(|| format!("Missing column {id} {col}"))?;
            let original = cells(
                table
                    .get(i + 1)
                    .with_context(|| format!("Unknown ID {id}"))?,
            )?;
            ensure!(
                original.get(idx) == Some(&c[2]),
                "Stale suffix_lines.md: {id} {col}"
            );
            ensure!(
                self.lines
                    .entry(id.clone())
                    .or_default()
                    .insert(col.clone(), c[3].clone())
                    .is_none(),
                "Duplicate suffix_lines.md: {id} {col}"
            );
        }
        Ok(())
    }
    pub fn line(&self, key: &str, col: &str) -> Option<&str> {
        self.lines.get(key)?.get(col).map(String::as_str)
    }
    pub fn strip(&self, s: &str) -> String {
        let paused = self.pause.replace_all(s, |c: &regex::Captures| {
            format!("{}{}", &c[1], c.get(3).map_or(&c[2], |v| v.as_str()))
        });
        let stretched = self.stretch.replace_all(&paused, |c: &regex::Captures| {
            let last = c[1].chars().last().unwrap();
            format!("{}-{last}-{last}", &c[1])
        });
        self.pattern
            .replace_all(&stretched, |c: &regex::Captures| self.forms[&c[0]].clone())
            .into_owned()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() -> Result<()> {
        let rules = Suffixes::new(serde_json::from_str(
            r#"{"Такума-сама":"Такума","Таку-бо":"Таку","Маки-тин":"Маки","Хвостиками-чан":"Хвостиками","Хвостиками-чан-сан":"Хвостиками"}"#,
        )?)?;
        assert_eq!(
            rules.strip("Т-Такума-сама, Таку-бо! Маки-тин, Хвостиками-чан-сан"),
            "Т-Такума, Таку! Маки, Хвостиками"
        );
        assert_eq!(
            rules.strip("К-Коичи... сама-а... Хаями-ча-ан!"),
            "К-Коичи... Хаями-и-и!"
        );
        let s = "сама, с-сама, самый-самый, по-большому, ф-фама, НеТакума-сама";
        assert_eq!(rules.strip(s), s);
        Ok(())
    }
}
