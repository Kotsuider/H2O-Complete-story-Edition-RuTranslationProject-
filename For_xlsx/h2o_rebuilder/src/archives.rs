use super::*;
use sha2::{Digest, Sha256};
use std::path::Path;

fn word(b: &[u8], i: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        b.get(i..i + 4)
            .context("Обрезанный заголовок")?
            .try_into()?,
    ) as usize)
}

// DSC uses canonical Huffman codes followed by a 12-bit distance for matches.
fn unpack(b: &[u8]) -> Result<Vec<u8>> {
    if !b.starts_with(b"DSC FORMAT 1.00\0") {
        return Ok(b.to_vec());
    }
    let mut key = word(b, 16)? as u32;
    let size = word(b, 20)?;
    let count = word(b, 24)?;
    ensure!(size <= 1_048_576 && count <= size, "Некорректная длина DSC");
    let mut lens = vec![];
    for (symbol, &byte) in b.get(32..544).context("DSC header")?.iter().enumerate() {
        let lo = 20021 * (key & 65535);
        let hi = (20021 * (key >> 16) + 346 * (key & 65535) + (lo >> 16)) & 65535;
        key = ((hi << 16) | (lo & 65535)).wrapping_add(1);
        let len = byte.wrapping_sub(hi as u8);
        ensure!(len <= 31, "Invalid DSC code length");
        if len != 0 {
            lens.push((len, symbol));
        }
    }
    lens.sort_unstable();
    let mut codes = HashMap::new();
    let (mut code, mut prev) = (0u32, 0u8);
    for (len, symbol) in lens {
        code <<= len - prev;
        ensure!(code < 1 << len, "Invalid DSC tree");
        codes.insert((len, code), symbol);
        code += 1;
        prev = len;
    }
    let mut pos = 544 * 8;
    let mut bits = |n: usize| -> Result<usize> {
        let mut value = 0;
        for _ in 0..n {
            value = value * 2
                + ((b.get(pos / 8).context("Truncated DSC")? >> (7 - pos % 8)) & 1) as usize;
            pos += 1;
        }
        Ok(value)
    };
    let mut out = Vec::with_capacity(size);
    for _ in 0..count {
        let mut value = 0;
        let mut found = None;
        for len in 1..=prev {
            value = value * 2 + bits(1)? as u32;
            if let Some(&sym) = codes.get(&(len, value)) {
                found = Some(sym);
                break;
            }
        }
        let sym = found.context("Invalid DSC symbol")?;
        if sym < 256 {
            out.push(sym as u8)
        } else {
            let dist = bits(12)? + 2;
            ensure!(dist <= out.len(), "Invalid DSC distance");
            for _ in 0..(sym & 255) + 2 {
                out.push(out[out.len() - dist]);
            }
        }
        ensure!(out.len() <= size, "DSC overflow");
    }
    ensure!(out.len() == size, "DSC size mismatch");
    Ok(out)
}

fn read_pack(b: &[u8], files: &mut Files, total: &mut usize) -> Result<()> {
    ensure!(b.starts_with(b"PackFile    "), "Ожидался архив PackFile");
    let count = word(b, 12)?;
    let base = 16 + count * 32;
    ensure!(count <= 199 && base <= b.len(), "Повреждён индекс");
    for r in b[16..base].chunks_exact(32) {
        let n = std::str::from_utf8(r[..16].split(|&x| x == 0).next().unwrap())?;
        ensure!(
            !n.is_empty() && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
            "Invalid name"
        );
        let start = base + word(r, 16)?;
        let end = start + word(r, 20)?;
        let data =
            unpack(b.get(start..end).context("Invalid PackFile offset")?).context(n.to_string())?;
        *total += data.len();
        ensure!(
            *total < 32_000_000 && files.len() < 199 && files.insert(n.to_owned(), data).is_none(),
            "Повтор или лишний сценарий {n}"
        );
    }
    Ok(())
}

pub fn load(game: &Path, meta: &Value) -> Result<(Files, bool)> {
    let mut files = Files::new();
    let mut total = 0;
    for id in 1000..=1011 {
        let path = game.join(format!("data{id:05}.arc"));
        (|| -> Result<()> {
            let f = fs::File::open(&path)?;
            let mut buf = vec![];
            f.take(16_000_001).read_to_end(&mut buf)?;
            ensure!(buf.len() <= 16_000_000, "Слишком большой архив");
            read_pack(&buf, &mut files, &mut total)
        })()
        .with_context(|| format!("Проверьте исходный архив {}", path.display()))?;
    }
    ensure!(files.len() == 199, "Ожидалось 199 сценариев");
    let (mut en, mut jp) = (true, true);
    for (name, data) in &files {
        let hash = format!("{:x}", Sha256::digest(data));
        let h = &meta["sources"][name];
        ensure!(
            h["en"] == hash || h["jp"] == hash,
            "Неизвестная версия сценария {name}"
        );
        en &= h["en"] == hash;
        jp &= h["jp"] == hash;
    }
    ensure!(en != jp, "Архивы из разных изданий игры");
    println!("Source: {}", if jp { "Japanese" } else { "English" });
    Ok((files, jp))
}
