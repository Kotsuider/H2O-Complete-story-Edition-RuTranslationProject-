use anyhow::{Context, Result, bail, ensure};
use encoding_rs::SHIFT_JIS;
use regex::Regex;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::PathBuf,
};
mod archives;
mod scenario;
mod suffix;

type Files = HashMap<String, Vec<u8>>;
fn string<'a>(files: &'a Files, key: &str) -> Result<&'a str> {
    Ok(
        std::str::from_utf8(files.get(key).with_context(|| format!("Missing {key}"))?)?
            .trim_start_matches('\u{feff}'),
    )
}
fn cells(line: &str) -> Result<Vec<String>> {
    let raw = line
        .trim()
        .strip_prefix('|')
        .and_then(|l| l.strip_suffix('|'))
        .context("Malformed Markdown")?;
    let mut start = 0;
    let mut out = vec![];
    for i in raw.match_indices('|').map(|x| x.0).chain([raw.len()]) {
        if i < raw.len() && raw[..i].ends_with('\\') {
            continue;
        }
        let mut s = raw[start..i]
            .trim_matches([' ', '\t'])
            .replace(r"\|", "|")
            .replace(r"\n", "\n");
        for (key, v) in [("&#32;", " "), ("&#9;", "\t")] {
            if s.starts_with(key) {
                s.replace_range(..key.len(), v)
            }
            if s.ends_with(key) {
                s.truncate(s.len() - key.len());
                s.push_str(v)
            }
        }
        out.push(s);
        start = i + 1;
    }
    Ok(out)
}
struct Data {
    ops: HashMap<u16, String>,
    ruf: HashMap<char, String>,
    suffix: suffix::Suffixes,
    scr_lines: HashMap<String, String>,
    overrides: Value,
    history: Value,
    japanese_source: bool,
    english: bool,
    strip: bool,
    br: Regex,
    choices: HashMap<String, String>,
}
impl Data {
    fn convert(&self, s: &str) -> String {
        let mut t = String::new();
        for c in s.chars() {
            if let Some(v) = self.ruf.get(&c) {
                t.push_str(v)
            } else {
                t.push(c)
            }
        }
        t
    }
    fn translate(&self, key: &str, s: &str) -> String {
        if !self.strip {
            return self.convert(s);
        }
        let mut text = s.to_owned();
        if let Some(changes) = self.overrides[key].as_object() {
            for (from, to) in changes {
                text = text.replace(from, to.as_str().unwrap())
            }
        }
        self.convert(&self.suffix.strip(&text))
    }
    fn rows(&self, name: &str, md: &str) -> Result<Vec<(String, String, String)>> {
        let mut it = md.lines().filter(|l| l.starts_with('|')).map(cells);
        let h = it.next().context("header")??;
        ensure!(h.get(1).is_some_and(|s| s == "Original") && h.iter().any(|s| s == "TL"));
        ensure!(it.next().context("separator")??.len() == h.len());
        let cols = ["TLE", "Edit", "TLC", "TL"]
            .into_iter()
            .filter(|&k| !self.english || k == "TL")
            .filter_map(|k| h.iter().position(|s| s == k))
            .collect::<Vec<_>>();
        let mut rows = vec![];
        for (idx, row) in it.enumerate() {
            let r = row?;
            ensure!(
                r.len() == h.len() && r[0].is_empty() && r[2].is_empty(),
                "Invalid cells at {}",
                idx + 3
            );
            let orig = if r[1] == "(empty)" {
                String::new()
            } else {
                r[1].clone()
            };
            let mut text = orig.clone();
            for &i in &cols {
                if !r[i].is_empty() && (r[i] != "." || h[i] == "TL") {
                    text = if r[i] == "(empty)" {
                        String::new()
                    } else {
                        let key = format!("{name}:{:04}", idx + 1);
                        if let Some(line) = self.suffix.line(&key, &h[i]).filter(|_| self.strip) {
                            self.convert(&self.br.replace_all(line, "\n"))
                        } else {
                            self.translate(&key, &self.br.replace_all(&r[i], "\n"))
                        }
                    };
                    break;
                }
            }
            ensure!(!text.contains('\0'));
            let expected = if self.japanese_source {
                let col = h
                    .iter()
                    .position(|s| s == "Japanese")
                    .context("Missing Japanese")?;
                r[col].clone()
            } else {
                orig.clone()
            };
            rows.push((orig, text, expected));
        }
        Ok(rows)
    }
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let cmd=args.next().context("build --game DIR --archive FILE --output DIR [--translation english|japanese] [--no-scr] [--no-suffixes]")?;
    ensure!(matches!(cmd.as_str(), "build" | "verify"));
    let (mut archive, mut output, mut english, mut strip, mut scr) =
        (None, None, false, false, true);
    let mut game = None;
    while let Some(k) = args.next() {
        match k.as_str() {
            "--game" => game = args.next().map(PathBuf::from),
            "--archive" => archive = args.next(),
            "--output" => output = args.next().map(PathBuf::from),
            "--translation" => {
                english = match args.next().as_deref() {
                    Some("english") => true,
                    Some("japanese") => false,
                    _ => bail!("Bad translation"),
                }
            }
            "--no-scr" => scr = false,
            "--no-suffixes" => strip = true,
            _ => bail!("Unknown option {k}"),
        }
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(archive.context("--archive")?)?)?;
    let mut files = Files::new();
    let mut total = 0;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let mut buf = vec![];
        ensure!(f.size() < 32_000_000);
        (&mut f).take(32_000_000).read_to_end(&mut buf)?;
        total += buf.len();
        ensure!(total < 160_000_000 && files.insert(f.name().to_owned(), buf).is_none());
    }
    let meta: Value = serde_json::from_str(string(&files, "metadata.json")?)?;
    ensure!(
        meta["version"] == 2,
        "Нужна таблица Translation.zip версии 2"
    );
    let (scripts, japanese_source) = archives::load(&game.context("--game")?, &meta)?;
    let mut choices = HashMap::new();
    let mut scene = "";
    for l in string(&files, "choices.md")?.lines() {
        if let Some(n) = l.strip_prefix("## ") {
            scene = n.trim()
        }
        if l.starts_with('|') {
            let c = cells(l)?;
            ensure!(c.len() == 3);
            if c[0].contains('.') && !c[2].is_empty() {
                ensure!(
                    choices
                        .insert(format!("{scene}:{}", c[0]), c[2].clone())
                        .is_none()
                )
            }
        }
    }
    let mut data = Data {
        history: meta["history"].clone(),
        scr_lines: HashMap::new(),
        ops: serde_json::from_value(meta["ops"].clone())?,
        ruf: serde_json::from_value(meta["ruf"].clone())?,
        suffix: suffix::Suffixes::load(&files)?,
        overrides: if files.contains_key("overrides.json") {
            serde_json::from_str(string(&files, "overrides.json")?)?
        } else {
            Value::Null
        },
        japanese_source,
        english,
        strip,
        br: Regex::new(r"(?i)<br\s*/?>")?,
        choices,
    };
    let mut pages: HashMap<&str, HashSet<usize>> = HashMap::new();
    let mut groups: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    for file in ["page_breaks.txt", "scr.txt"] {
        for line in string(&files, file)?.lines() {
            let l = line.split('#').next().unwrap().trim();
            if l.is_empty() {
                continue;
            }
            let (n, r) = l.split_once(':').context("Invalid rule")?;
            if file == "scr.txt" {
                let (a, b) = r.split_once('-').context("Invalid range")?;
                groups.entry(n).or_default().push((a.parse()?, b.parse()?));
            } else {
                ensure!(pages.entry(n).or_default().insert(r.parse()?))
            }
        }
    }
    if files.contains_key("scr_lines.md") {
        data.scr_lines = scenario::scr_lines(&data, &files, &groups)?;
    }
    if !scr {
        groups.clear();
    }
    let mut results = HashMap::new();
    for item in meta["scenes"].as_array().context("scenes")? {
        let name = item.as_str().context("name")?;
        ensure!(!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        let bin = scripts.get(name).context("scenario")?;
        let key = format!("tables/{name}.md");
        let rows = if files.contains_key(&key) {
            data.rows(name, string(&files, &key)?)
                .context(name.to_owned())?
        } else {
            vec![]
        };
        let built = scenario::build(
            &data,
            name,
            bin,
            rows,
            pages.remove(name).unwrap_or_default(),
            groups.remove(name).unwrap_or_default(),
        )
        .context(name.to_owned())?;
        ensure!(results.insert(name, built).is_none());
    }
    ensure!(results.len() == 199 && pages.is_empty() && groups.is_empty());
    if cmd == "build" {
        let out = output.context("--output")?;
        fs::create_dir_all(&out)?;
        ensure!(
            fs::read_dir(&out)?.next().is_none(),
            "Output directory must be empty"
        );
        for (n, b) in &results {
            fs::write(out.join(n), b)?
        }
    }
    println!("OK: {} scenarios", results.len());
    Ok(())
}
