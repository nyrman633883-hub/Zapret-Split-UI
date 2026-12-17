use std::cmp::Ordering;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ParsedProfile {
    pub name: String,
    pub raw_args: Vec<String>,
    pub is_template: bool,
    pub is_udp: bool,
    pub is_tcp: bool,
    pub lua_desyncs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct StrategyInfo {
    pub file_name: String,
    pub display_name: String,
    pub global_args: Vec<String>,
    pub profiles: Vec<ParsedProfile>,
    pub tcp_desync_recipe: Vec<String>,
    pub udp_desync_recipe: Vec<String>,
}

pub fn discover_strategies(root: &Path) -> Vec<StrategyInfo> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".bat") && !lower.starts_with("service") {
                Some(name)
            } else {
                None
            }
        })
        .collect();

    files.sort_by(|a, b| natural_cmp(a, b));

    files
        .into_iter()
        .filter_map(|file_name| parse_bat_strategy(root, &file_name))
        .collect()
}

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();

    loop {
        match (ai.peek(), bi.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ac), Some(bc)) if ac.is_ascii_digit() && bc.is_ascii_digit() => {
                let mut an = String::new();
                while let Some(&c) = ai.peek() {
                    if c.is_ascii_digit() {
                        an.push(c);
                        ai.next();
                    } else {
                        break;
                    }
                }
                let mut bn = String::new();
                while let Some(&c) = bi.peek() {
                    if c.is_ascii_digit() {
                        bn.push(c);
                        bi.next();
                    } else {
                        break;
                    }
                }
                let av: u64 = an.parse().unwrap_or(0);
                let bv: u64 = bn.parse().unwrap_or(0);
                match av.cmp(&bv) {
                    Ordering::Equal => continue,
                    other => return other,
                }
            }
            (Some(&ac), Some(&bc)) => {
                let ord = ac.to_ascii_lowercase().cmp(&bc.to_ascii_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

pub fn parse_bat_strategy(root: &Path, file_name: &str) -> Option<StrategyInfo> {
    let content = fs::read_to_string(root.join(file_name)).ok()?;
    let mut capture = false;
    let mut collected_lines: Vec<String> = Vec::new();

    for raw_line in content.lines() {
        let mut line = raw_line.trim().to_string();
        if !capture {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("start ") {
                if let Some(idx) = lower.find("winws2.exe\"") {
                    line = line[idx + "winws2.exe\"".len()..].trim().to_string();
                    capture = true;
                }
            }
        }
        if capture {
            if line.is_empty() {
                continue;
            }
            let continues = line.ends_with('^');
            if continues {
                line.pop();
            }
            let cleaned = line.trim().to_string();
            if !cleaned.is_empty() {
                collected_lines.push(cleaned);
            }
            if !continues {
                break;
            }
        }
    }

    if collected_lines.is_empty() {
        return None;
    }

    let joined = collected_lines.join(" ");
    let tokens = split_cmd_tokens(&joined);

    let mut global_args: Vec<String> = Vec::new();
    let mut profiles: Vec<ParsedProfile> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut in_profiles = false;

    for tok in tokens {
        if tok == "--new" {
            if !current.is_empty() {
                profiles.push(build_profile(current));
                current = Vec::new();
            }
            in_profiles = true;
            continue;
        }
        if !in_profiles
            && (tok.starts_with("--template=")
                || tok.starts_with("--name=")
                || tok == "%YoutubeWSProfile%")
        {
            in_profiles = true;
        }
        if in_profiles {
            current.push(tok);
        } else {
            global_args.push(tok);
        }
    }
    if !current.is_empty() {
        profiles.push(build_profile(current));
    }

    let tcp_desync_recipe = extract_recipe(&profiles, true);
    let udp_desync_recipe = extract_recipe(&profiles, false);
    let display_name = file_name.trim_end_matches(".bat").to_string();

    Some(StrategyInfo {
        file_name: file_name.to_string(),
        display_name,
        global_args,
        profiles,
        tcp_desync_recipe,
        udp_desync_recipe,
    })
}

fn build_profile(args: Vec<String>) -> ParsedProfile {
    let mut name = String::new();
    let mut is_template = false;
    let mut is_udp = false;
    let mut is_tcp = false;
    let mut lua_desyncs = Vec::new();

    for a in &args {
        if let Some(v) = a.strip_prefix("--name=") {
            name = v.trim_matches('"').to_string();
        } else if let Some(v) = a.strip_prefix("--template=") {
            is_template = true;
            name = format!("template:{}", v.trim_matches('"'));
        } else if a.starts_with("--filter-udp=") {
            is_udp = true;
        } else if a.starts_with("--filter-tcp=") {
            is_tcp = true;
        } else if let Some(v) = a.strip_prefix("--lua-desync=") {
            lua_desyncs.push(v.to_string());
        }
    }

    if name.is_empty() {
        name = "Unnamed".to_string();
    }

    ParsedProfile {
        name,
        raw_args: args,
        is_template,
        is_udp,
        is_tcp,
        lua_desyncs,
    }
}

fn extract_recipe(profiles: &[ParsedProfile], want_tcp: bool) -> Vec<String> {
    let preferred_names: &[&str] = if want_tcp {
        &["Domain TLS", "Youtube", "IP TLS"]
    } else {
        &["Domain Quic", "IP Quic"]
    };

    for pname in preferred_names {
        if let Some(p) = profiles
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pname) && !p.lua_desyncs.is_empty())
        {
            return p.lua_desyncs.clone();
        }
    }

    for p in profiles {
        if !p.is_template
            && ((want_tcp && p.is_tcp) || (!want_tcp && p.is_udp))
            && !p.lua_desyncs.is_empty()
        {
            return p.lua_desyncs.clone();
        }
    }

    if want_tcp {
        vec!["multisplit:pos=1:seqovl=568:seqovl_pattern=tls_4pda".to_string()]
    } else {
        vec!["fake:blob=quic_google:repeats=6".to_string()]
    }
}

pub fn split_cmd_tokens(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;

    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                cur.push(ch);
            }
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn parses_all_bat_strategies_with_profiles() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let strategies = discover_strategies(root);
        assert!(strategies.len() >= 20, "expected >=20 strategies, got {}", strategies.len());
        for s in &strategies {
            assert!(
                s.global_args.iter().any(|a| a.contains("zapret-antidpi.lua")),
                "{} missing zapret-antidpi.lua in global_args: {:?}",
                s.file_name,
                s.global_args
            );
            assert!(
                s.profiles.len() >= 8,
                "{} has too few profiles: {}",
                s.file_name,
                s.profiles.len()
            );
        }
    }
}
