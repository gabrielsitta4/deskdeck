use std::path::PathBuf;

const SPACE: [&str; 3] = ["padding", "margin", "gap"];

fn web() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web")
}

fn numbers(v: &str, unit: &str) -> Vec<f64> {
    let b = v.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() || b[i] == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
            let s = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let word_start = s == 0 || !(b[s - 1].is_ascii_alphanumeric() || b[s - 1] == b'-' && s > 1 && b[s - 2].is_ascii_alphanumeric());
            if word_start && v[i..].starts_with(unit) && !v[i + unit.len()..].starts_with(|c: char| c.is_ascii_alphabetic()) {
                out.push(v[s..i].parse().unwrap_or(0.0));
            }
        } else {
            i += 1;
        }
    }
    out
}

fn has_color(v: &str) -> bool {
    let b = v.as_bytes();
    let hex = (0..b.len()).any(|i| {
        b[i] == b'#' && {
            let n = b[i + 1..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
            [3, 4, 6, 8].contains(&n) && b.get(i + 1 + n).is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'-')
        }
    });
    hex || ["rgb(", "rgba(", "hsl(", "hsla("].iter().any(|f| v.contains(f))
}

fn check_decl(sel: &str, at: &str, prop: &str, val: &str) -> Option<&'static str> {
    if prop.starts_with("--") || at.starts_with("@font-face") {
        return None;
    }
    if val.contains("!important") && sel != "[hidden]" {
        return Some("!important");
    }
    if has_color(val) {
        return Some("raw color");
    }
    if SPACE.iter().any(|p| prop.starts_with(p) || prop.ends_with(&format!("-{p}"))) && numbers(val, "px").iter().any(|n| *n > 3.0) {
        return Some("raw spacing");
    }
    if prop.ends_with("radius") && (numbers(val, "px").iter().any(|n| *n > 3.0) || val.contains('%')) {
        return Some("raw radius");
    }
    if prop == "font-size" && !numbers(val, "px").is_empty() {
        return Some("raw font size");
    }
    if prop == "line-height" && !numbers(val, "px").is_empty() {
        return Some("raw line height");
    }
    if prop == "font-weight" && val.trim().parse::<u32>().is_ok() {
        return Some("raw font weight");
    }
    if prop == "z-index" && val.trim().parse::<i32>().is_ok() {
        return Some("raw z-index");
    }
    if (prop.starts_with("transition") || prop.starts_with("animation")) && (numbers(val, "s").iter().chain(numbers(val, "ms").iter()).any(|n| *n > 0.0)) {
        return Some("raw duration");
    }
    None
}

fn check_css(name: &str, src: &str, bad: &mut Vec<String>) {
    let mut stack: Vec<String> = vec![];
    let mut buf = String::new();
    let mut line = 1;
    let mut start_line = 1;
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        if c == '/' && chars.peek() == Some(&'*') {
            let mut prev = ' ';
            for d in chars.by_ref() {
                if d == '\n' {
                    line += 1;
                }
                if prev == '*' && d == '/' {
                    break;
                }
                prev = d;
            }
            continue;
        }
        match c {
            '{' => {
                stack.push(buf.trim().to_string());
                buf.clear();
                start_line = line;
            }
            ';' | '}' => {
                let decl = buf.trim().to_string();
                buf.clear();
                if let Some((p, v)) = decl.split_once(':').filter(|_| !stack.is_empty()) {
                    let sel = stack.last().map(String::as_str).unwrap_or("");
                    let at = stack.iter().find(|s| s.starts_with('@')).map(String::as_str).unwrap_or("");
                    if let Some(why) = check_decl(sel, at, p.trim(), v.trim()) {
                        bad.push(format!("{name}:{start_line}: {why}: {sel} {{ {decl} }}"));
                    }
                }
                if c == '}' {
                    stack.pop();
                }
                start_line = line;
            }
            _ => buf.push(c),
        }
    }
}

fn check_rust(name: &str, src: &str, bad: &mut Vec<String>) {
    for (i, l) in src.lines().enumerate() {
        let mut rest = l;
        while let Some(p) = rest.find("style=\"").or_else(|| rest.find("style=\\\"")) {
            let tail = &rest[p..];
            let q = tail.find('"').unwrap_or(0) + 1;
            let end = tail[q..].find('"').map(|e| q + e).unwrap_or(tail.len());
            if !tail[q..end].contains('{') {
                bad.push(format!("{name}:{}: static inline style: {}", i + 1, tail[..end.min(tail.len())].trim()));
            }
            rest = &tail[end.min(tail.len())..];
            if rest.len() <= 1 {
                break;
            }
            rest = &rest[1..];
        }
        if l.contains("set_property(\"transition\"") {
            bad.push(format!("{name}:{}: transition set from Rust", i + 1));
        }
    }
}

fn main() {
    let mut bad = vec![];
    let mut files: Vec<PathBuf> = vec![web().join("tokens.css"), web().join("style.css")];
    let mut rs: Vec<PathBuf> = vec![];
    for e in std::fs::read_dir(web().join("src")).expect("web/src").flatten() {
        let p = e.path();
        match p.extension().and_then(|x| x.to_str()) {
            Some("css") => files.push(p),
            Some("rs") => rs.push(p),
            _ => {}
        }
    }
    files.sort();
    rs.sort();
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        check_css(&name, &std::fs::read_to_string(f).unwrap(), &mut bad);
    }
    for f in &rs {
        let name = format!("src/{}", f.file_name().unwrap().to_string_lossy());
        check_rust(&name, &std::fs::read_to_string(f).unwrap(), &mut bad);
    }
    for b in &bad {
        println!("{b}");
    }
    println!("{} files, {} problems", files.len() + rs.len(), bad.len());
    if !bad.is_empty() {
        std::process::exit(1);
    }
}
