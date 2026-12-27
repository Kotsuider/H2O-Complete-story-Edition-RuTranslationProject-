use super::*;
fn word(b: &[u8], p: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(b.get(p..p + 4).context("Short operand")?.try_into()?) as usize)
}
fn put(b: &mut [u8], p: usize, v: usize) {
    b[p..p + 4].copy_from_slice(&(v as u32).to_le_bytes())
}
fn z(b: &[u8], p: usize) -> Result<&[u8]> {
    let s = b.get(p..).context("String pointer")?;
    Ok(&s[..s.iter().position(|&c| c == 0).context("Missing NUL")?])
}
pub(super) fn scr_lines(
    d: &Data,
    files: &Files,
    groups: &HashMap<&str, Vec<(usize, usize)>>,
) -> Result<HashMap<String, String>> {
    let mut lines = string(files, "scr_lines.md")?
        .lines()
        .filter(|s| !s.trim().is_empty() && !s.starts_with('#'))
        .map(cells);
    ensure!(
        lines.next().context("Missing SCR header")?? == ["ID", "Исходный TL", "После склейки"],
        "Bad SCR header"
    );
    ensure!(
        lines.next().context("Missing SCR separator")?? == ["---"; 3],
        "Bad SCR separator"
    );
    let mut result = HashMap::new();
    for row in lines {
        let [id, source, target]: [String; 3] = row?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Invalid scr_lines.md row"))?;
        let (scene, range) = id.split_once(':').context("Invalid SCR ID")?;
        let (a, b) = range.split_once('-').context("Invalid SCR range")?;
        let (a, b) = (a.parse::<usize>()?, b.parse::<usize>()?);
        ensure!(
            a > 0
                && a < b
                && id == format!("{scene}:{a:04}-{b:04}")
                && groups.get(scene).is_some_and(|g| g.contains(&(a, b))),
            "Unknown SCR group {id}"
        );
        let mut table = string(files, &format!("tables/{scene}.md"))?
            .lines()
            .filter(|s| s.starts_with('|'))
            .map(cells);
        let col = table
            .next()
            .context("Missing header")??
            .iter()
            .position(|s| s == "TL")
            .context("Missing TL")?;
        let mut parts = Vec::new();
        for r in table.skip(a).take(b - a + 1) {
            let r = r?;
            parts.push(r.get(col).context("Missing TL cell")?.trim().to_owned());
        }
        ensure!(
            parts.len() == b - a + 1 && parts.join(" ") == source,
            "Stale scr_lines.md: {id}"
        );
        ensure!(
            !target.trim().is_empty() && !target.contains('\0'),
            "Empty or invalid SCR replacement {id}"
        );
        let text = d.br.replace_all(&target, "\n");
        for candidate in [
            d.convert(&text),
            d.translate(&format!("{scene}:{a:04}"), &text),
        ] {
            ensure!(
                encode(&wrap(&candidate))?.len() <= 255,
                "SCR replacement exceeds 255 bytes: {id}"
            );
        }
        ensure!(
            result.insert(id.clone(), target).is_none(),
            "Duplicate scr_lines.md: {id}"
        );
    }
    Ok(result)
}
fn encode(t: &str) -> Result<Vec<u8>> {
    let (b, _, bad) = SHIFT_JIS.encode(t);
    ensure!(!bad, "CP932: {t}");
    Ok(b.into_owned())
}
fn wrap(text: &str) -> String {
    let mut lines = vec![];
    for raw in text.replace("\r\n", "\n").split('\n') {
        let s: Vec<_> = raw.chars().collect();
        if s.is_empty() {
            lines.push(String::new())
        }
        let mut a = 0;
        while a < s.len() {
            let mut b = a;
            while b < s.len() {
                let mut p = b + 1;
                while p < s.len() && !matches!(s[p], ' ' | '-') {
                    p += 1
                }
                if s.get(p) == Some(&'-') {
                    p += 1
                }
                if p - a > 50 {
                    break;
                }
                b = p;
            }
            if b == a {
                b = (a + 50).min(s.len())
            }
            if b < s.len() && "，。？！」』】）’”".contains(s[b]) {
                b += 1
            }
            lines.push(s[a..b].iter().collect());
            a = b;
            while s.get(a) == Some(&' ') {
                a += 1
            }
        }
    }
    lines.join("\r\n")
}
struct Op {
    start: usize,
    code: u16,
    end: usize,
    jumps: Vec<usize>,
    opts: Vec<usize>,
    voice: bool,
}
fn parse(d: &Data, b: &[u8]) -> Result<Vec<Op>> {
    let (mut p, mut far, mut voice) = (0, 0, false);
    let mut ops = vec![];
    while p < b.len() {
        let start = p;
        let code = u16::from_le_bytes(b.get(p..p + 2).context("opcode")?.try_into()?);
        p += 2;
        let mut jumps = vec![];
        let mut opts = vec![];
        match code {
            0xa9 | 0xb0 | 0xb4 | 0xfd => {
                let n = word(b, p)?;
                p += 4;
                ensure!(n < 65536);
                for _ in 0..n {
                    if code != 0xa9 {
                        opts.push(p);
                        p += z(b, p)?.len() + 1
                    }
                    if matches!(code, 0xa9 | 0xfd) {
                        jumps.push(p);
                        p += 4
                    }
                }
            }
            _ => {
                for c in d
                    .ops
                    .get(&code)
                    .with_context(|| format!("Opcode {code:x} at {start:x}"))?
                    .chars()
                {
                    match c {
                        'z' => p += z(b, p)?.len() + 1,
                        'h' => p += 2,
                        'c' => {
                            jumps.push(p);
                            p += 4
                        }
                        'm' | 'i' => p += 4,
                        _ => bail!("Unknown operand"),
                    }
                }
            }
        }
        ensure!(p <= b.len());
        for &j in &jumps {
            far = far.max(word(b, j)?)
        }
        ops.push(Op {
            start,
            code,
            end: p,
            jumps,
            opts,
            voice,
        });
        match code {
            0x84 | 0x85 => voice = true,
            0x11 | 0xc0..=0xc2 => voice = false,
            0x10 if word(b, start + 6)? != 0 => voice = false,
            _ => {}
        }
        if code == 0xc2 && far < p {
            break;
        }
    }
    Ok(ops)
}
// 0x110 writes two inline strings to the backlog. Capture the original
// message numbers and selected text before SCR can merge or remove rows.
fn history_entries(
    d: &Data,
    name: &str,
    ops: &[Op],
    rows: &[(String, String, String)],
) -> Result<HashMap<usize, Vec<u8>>> {
    let mut result = HashMap::new();
    let mut row = 0;
    for op in ops {
        if op.code == 16 {
            row += 1;
        }
        if op.code != 0x110 {
            continue;
        }
        let key = format!("{name}:{row:04}");
        let rule = &d.history[&key];
        let speaker = rule["speaker"]
            .as_str()
            .with_context(|| format!("Missing history entry {key}"))?;
        let text = if let Some(ids) = rule["rows"].as_array() {
            let mut parts = Vec::new();
            for id in ids {
                let index = id
                    .as_u64()
                    .and_then(|i| i.checked_sub(1))
                    .context("Bad history row")?;
                let part = rows
                    .get(index as usize)
                    .context("Missing history row")?
                    .1
                    .trim();
                ensure!(!part.is_empty(), "Empty history source {key}");
                parts.push(part);
            }
            parts.join(" ")
        } else {
            let layer = if d.english { "english" } else { "japanese" };
            d.translate(&key, rule[layer].as_str().context("Missing history note")?)
        };
        let mut bytes = encode(&d.convert(speaker))?;
        let body = encode(&text)?;
        // scrmsg._bp copies the speaker to +224, text to +256 and ruby data to +512.
        ensure!(
            !bytes.is_empty()
                && bytes.len() < 32
                && !bytes.contains(&0)
                && !body.is_empty()
                && body.len() < 256
                && !body.contains(&0),
            "Invalid history strings at {key}: {} / {} bytes",
            bytes.len(),
            body.len()
        );
        bytes.push(0);
        bytes.extend(body);
        if bytes.len() % 2 != 0 {
            bytes.push(b' ');
        }
        bytes.push(0);
        result.insert(op.start, bytes);
    }
    Ok(result)
}

pub(super) fn build(
    d: &Data,
    name: &str,
    b: &[u8],
    mut rows: Vec<(String, String, String)>,
    pages: HashSet<usize>,
    mut groups: Vec<(usize, usize)>,
) -> Result<Vec<u8>> {
    let ops = parse(d, b)?;
    let ids: Vec<_> = ops
        .iter()
        .enumerate()
        .filter_map(|(i, o)| (o.code == 16).then_some(i))
        .collect();
    ensure!(
        ids.len() == rows.len(),
        "Expected {} messages, got {}",
        ids.len(),
        rows.len()
    );
    for (i, &idx) in ids.iter().enumerate() {
        let raw = z(b, word(b, ops[idx].start + 10)?)?;
        let text = SHIFT_JIS
            .decode_without_bom_handling_and_without_replacement(raw)
            .context("Invalid CP932")?;
        ensure!(
            text.replace("\r\n", "\n").replace('\r', "\n") == rows[i].2,
            "Original differs at {}",
            i + 1
        );
    }
    let history = history_entries(d, name, &ops, &rows)?;
    let mut clears = HashSet::new();
    let mut targets = HashSet::new();
    for o in &ops {
        for &j in &o.jumps {
            targets.insert(word(b, j)?);
        }
    }
    for &id in &pages {
        ensure!(id > 0 && id <= ids.len());
        let mut i = ids[id - 1];
        while i > 0 && matches!(ops[i - 1].code, 0xfe | 0x14 | 0x84 | 0x85) {
            i -= 1
        }
        if i > 0 && ops[i - 1].code == 17 {
            continue;
        }
        ensure!(id == 1 || word(b, ops[ids[id - 2]].start + 6)? != 0);
        ensure!(
            !targets
                .iter()
                .any(|&t| ops[i].start < t && t <= ops[ids[id - 1]].start)
        );
        clears.insert(i);
    }
    let mut removed = HashSet::new();
    let mut merged = HashSet::new();
    groups.sort_unstable();
    let mut prev = 0;
    for &(a, last) in &groups {
        ensure!(prev < a && a < last && last <= ids.len());
        prev = last;
        let range = &ops[ids[a - 1]..=ids[last - 1]];
        ensure!(
            !targets
                .iter()
                .any(|&t| range[0].end <= t && t < range.last().unwrap().end)
        );
        for o in range {
            ensure!(
                o.code == 0xfe
                    || (o.code == 16
                        && !o.voice
                        && word(b, o.start + 2)? == 0
                        && word(b, o.start + 6)? == 1)
            )
        }
        let mut parts = vec![];
        for i in a - 1..last {
            let s = if i == a - 1 {
                rows[i].1.trim_end()
            } else {
                ensure!(!pages.contains(&(i + 1)));

                rows[i].1.trim()
            };
            ensure!(!s.trim().is_empty(), "Empty SCR row {}", i + 1);
            parts.push(s);
        }
        let combined = match d.scr_lines.get(&format!("{name}:{a:04}-{last:04}")) {
            Some(text) if d.english => {
                d.translate(&format!("{name}:{a:04}"), &d.br.replace_all(text, "\n"))
            }
            _ => parts.join(" "),
        };
        if encode(&wrap(&combined))?.len() > 255 {
            eprintln!("SCR {name}:{a:04}-{last:04}: keeping separate clicks (>255 bytes)");
            continue;
        }
        removed.extend(a..last);
        rows[a - 1].1 = combined;
        merged.insert(a - 1);
    }
    // Rebuild instructions and record relocation sites before allocating the deduplicated pool.
    let mut out = vec![];
    let mut addr = HashMap::new();
    let mut jumps = vec![];
    let mut pool = vec![];
    let mut pointers = vec![];
    let mut offsets = HashMap::new();
    let (mut row, mut choice) = (0, 0);
    let mut pending = String::new();
    for (index, o) in ops.iter().enumerate() {
        addr.insert(o.start, out.len());
        if clears.contains(&index) {
            out.extend(17u16.to_le_bytes());
            pending.clear()
        }
        let pos = out.len();
        if o.code == 0x110 {
            out.extend(o.code.to_le_bytes());
            out.extend(&history[&o.start]);
            continue;
        }
        if matches!(o.code, 0xb0 | 0xb4) {
            choice += 1;
            out.extend(&b[o.start..o.start + 6]);
            for (j, &start) in o.opts.iter().enumerate() {
                let key = format!("{name}:{choice}.{}", j + 1);
                if let Some(s) = d.choices.get(&key) {
                    let mut v = encode(&d.translate(&key, s))?;
                    if o.code == 0xb0 && v.len() % 2 == 1 {
                        v.push(32)
                    }
                    out.extend(v)
                } else {
                    out.extend(z(b, start)?)
                }
                out.push(0)
            }
            pending.clear();
            continue;
        }
        if o.code == 16 {
            let i = row;
            row += 1;
            if removed.contains(&i) {
                continue;
            }
            let (original, mut text, _) = std::mem::take(&mut rows[i]);
            if !pending.is_empty()
                && original.starts_with(' ')
                && !text.is_empty()
                && !text.starts_with(char::is_whitespace)
                && !pending.ends_with(char::is_whitespace)
            {
                text.insert(0, ' ')
            }
            let rendered = wrap(&format!("{pending}{text}"));
            let wrapped = if text.is_empty() {
                text
            } else if let Some(s) = rendered.strip_prefix(&pending) {
                s.to_owned()
            } else {
                format!("\r\n{}", wrap(text.trim_start_matches(' ')))
            };
            if word(b, o.start + 6)? == 0 {
                pending.push_str(&wrapped);
                pending = pending.rsplit('\n').next().unwrap().to_owned()
            } else {
                pending.clear()
            }
            let bytes = encode(&wrapped)?;
            ensure!(
                !merged.contains(&i) || bytes.len() <= 255,
                "SCR {}: {} bytes",
                i + 1,
                bytes.len()
            );
            let offset = *offsets.entry(wrapped).or_insert_with(|| {
                let n = pool.len();
                pool.extend(bytes);
                pool.push(0);
                n
            });
            pointers.push((pos + 10, offset));
        } else if matches!(o.code, 0x11 | 0xc2 | 0xa9 | 0xfd) || !o.jumps.is_empty() {
            pending.clear()
        }
        for &j in &o.jumps {
            jumps.push((pos + j - o.start, word(b, j)?))
        }
        if o.code == 0xae && !groups.is_empty() {
            jumps.push((pos + 2, word(b, o.start + 2)?))
        }
        out.extend(&b[o.start..o.end]);
    }
    if ids.is_empty() && choice == 0 {
        return Ok(b.to_vec());
    }
    let end = out.len();
    addr.insert(ops.last().context("empty")?.end, end);
    for (p, t) in jumps {
        put(
            &mut out,
            p,
            *addr.get(&t).with_context(|| format!("Bad jump {t:x}"))?,
        )
    }
    for (p, t) in pointers {
        put(&mut out, p, end + t)
    }
    if rows.is_empty() {
        out.extend(&b[ops.last().unwrap().end..])
    } else {
        out.extend(pool)
    }
    ensure!(
        (groups.is_empty() && pages.is_empty()) || out.len() <= 65536,
        "Scenario exceeds 64 KiB"
    );
    Ok(out)
}
