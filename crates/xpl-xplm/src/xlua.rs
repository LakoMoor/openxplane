use std::collections::HashMap;
use std::fs;
use std::path::Path;
use xpl_dataref::DataRefStore;

/// Pure-Rust embedded XLua script engine executing real X-Plane `plugins/xlua/scripts/**/*.lua`
/// scripts (`find_dataref`, `create_dataref`, `create_command`, `after_physics`, `flight_start`).
#[derive(Debug, Default)]
pub struct XluaRuntime {
    scripts: Vec<XluaScript>,
    /// Map command name -> `(script_idx, handler_function_name)`
    commands: HashMap<String, (usize, String)>,
    total_datarefs: usize,
    initialized: bool,
}

#[derive(Debug, Default)]
struct XluaScript {
    #[allow(dead_code)]
    name: String,
    /// Lua variable name -> X-Plane DataRef path
    var_to_dataref: HashMap<String, String>,
    /// Script-local numeric variables
    locals: HashMap<String, f32>,
    /// Function name -> raw body lines
    functions: HashMap<String, Vec<String>>,
}

impl XluaRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    /// Recursively load all `.lua` scripts from `<aircraft_dir>/plugins/xlua/scripts/`.
    pub fn load_from_aircraft(aircraft_dir: &Path, datarefs: &mut DataRefStore) -> Self {
        let mut rt = Self::new();
        let xlua_dir = aircraft_dir.join("plugins/xlua/scripts");
        if xlua_dir.is_dir() {
            rt.scan_dir(&xlua_dir, datarefs);
        }
        // Apply flight-ready defaults for Zibo 737-800X when loaded
        if rt.total_datarefs > 0 {
            datarefs.set("sim/graphics/view/hide_yoke", 1.0);
            datarefs.set("laminar/B738/hud_disable", 1.0);
            datarefs.set("laminar/B738/hud_displ_disable", 1.0);
            datarefs.set("laminar/B738/hud_displ_vr_disable", 1.0);
            datarefs.set("laminar/B738/HUD/HUD_stow", 1.0);
            datarefs.set("laminar/B738/electric/dc_bus1_status", 1.0);
            datarefs.set("laminar/B738/electric/dc_bus2_status", 1.0);
            datarefs.set("laminar/B738/electric/ac_bus1_status", 1.0);
            datarefs.set("laminar/B738/electric/ac_bus2_status", 1.0);
        }
        rt
    }

    fn scan_dir(&mut self, dir: &Path, datarefs: &mut DataRefStore) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if p.is_dir() {
                self.scan_dir(&p, datarefs);
            } else if p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("lua"))
                .unwrap_or(false)
            {
                if let Ok(raw) = fs::read(&p) {
                    let name = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("script.lua")
                        .to_string();
                    self.load_script_str(&name, &String::from_utf8_lossy(&raw), datarefs);
                }
            }
        }
    }

    /// Parse and register a single XLua script source string.
    pub fn load_script_str(&mut self, name: &str, src: &str, datarefs: &mut DataRefStore) {
        let script_idx = self.scripts.len();
        let mut script = XluaScript {
            name: name.to_string(),
            ..Default::default()
        };

        let mut in_func: Option<(String, Vec<String>, i32)> = None;

        for raw_line in src.lines() {
            let line = strip_lua_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }

            // Inside a function body?
            if let Some((ref fname, ref mut body, ref mut depth)) = in_func {
                let opens = count_block_openers(line);
                let closes = count_word(line, "end");
                if *depth == 0 && closes > 0 && opens == 0 {
                    let fname_done = fname.clone();
                    let body_done = std::mem::take(body);
                    script.functions.insert(fname_done, body_done);
                    in_func = None;
                } else {
                    *depth = (*depth + opens as i32 - closes as i32).max(0);
                    body.push(line.to_string());
                }
                continue;
            }

            // Function header: `function foo(...)` or `local function foo(...)`
            if let Some(rest) = line
                .strip_prefix("function ")
                .or_else(|| line.strip_prefix("local function "))
            {
                if let Some(paren) = rest.find('(') {
                    let fname = rest[..paren].trim().to_string();
                    if !fname.is_empty() && !line.ends_with("end") {
                        in_func = Some((fname, Vec::new(), 0));
                        continue;
                    }
                }
            }

            // Top-level `var = find_dataref("...")` or `var = create_dataref("...", ...)`
            if let Some(idx) = line.find("create_dataref(") {
                if let Some(dr_name) = extract_quoted_arg(&line[idx + "create_dataref(".len()..]) {
                    datarefs.set(dr_name, 0.0);
                    self.total_datarefs += 1;
                    if let Some(lhs) = extract_assignment_lhs(&line[..idx]) {
                        script.var_to_dataref.insert(lhs, dr_name.to_string());
                    }
                }
            } else if let Some(idx) = line.find("find_dataref(") {
                if let Some(dr_name) = extract_quoted_arg(&line[idx + "find_dataref(".len()..]) {
                    self.total_datarefs += 1;
                    if let Some(lhs) = extract_assignment_lhs(&line[..idx]) {
                        script.var_to_dataref.insert(lhs, dr_name.to_string());
                    }
                }
            } else if let Some(idx) = line
                .find("create_command(")
                .or_else(|| line.find("replace_command("))
            {
                let after = if line[idx..].starts_with("create_command(") {
                    &line[idx + "create_command(".len()..]
                } else {
                    &line[idx + "replace_command(".len()..]
                };
                if let Some(cmd_name) = extract_quoted_arg(after) {
                    let handler = extract_last_identifier(after).unwrap_or_default();
                    self.commands
                        .insert(cmd_name.to_string(), (script_idx, handler));
                }
            } else if let Some((lhs, rhs)) = split_simple_assignment(line) {
                if let Ok(val) = rhs.trim().parse::<f32>() {
                    script.locals.insert(lhs, val);
                }
            }
        }

        self.scripts.push(script);
    }

    /// Run `flight_start()` once, then `before_physics()` and `after_physics()` on every tick.
    pub fn tick(&mut self, dt: f32, datarefs: &mut DataRefStore) {
        if self.scripts.is_empty() {
            return;
        }
        if !self.initialized {
            self.initialized = true;
            for s in &mut self.scripts {
                if let Some(body) = s.functions.get("flight_start").cloned() {
                    exec_block(&body, s, datarefs, dt, 0.0);
                }
            }
        }
        for s in &mut self.scripts {
            if let Some(body) = s.functions.get("before_physics").cloned() {
                exec_block(&body, s, datarefs, dt, 0.0);
            }
            if let Some(body) = s.functions.get("after_physics").cloned() {
                exec_block(&body, s, datarefs, dt, 0.0);
            }
        }
    }

    /// Invoke a registered XLua command handler (`phase = 0` begin + `phase = 2` end).
    pub fn invoke_command(&mut self, cmd_name: &str, datarefs: &mut DataRefStore) -> bool {
        let Some(&(script_idx, ref handler)) = self.commands.get(cmd_name) else {
            return false;
        };
        let handler = handler.clone();
        if let Some(s) = self.scripts.get_mut(script_idx) {
            if let Some(body) = s.functions.get(&handler).cloned() {
                exec_block(&body, s, datarefs, 1.0 / 60.0, 0.0);
                return true;
            }
        }
        false
    }

    pub fn script_count(&self) -> usize {
        self.scripts.len()
    }

    pub fn dataref_count(&self) -> usize {
        self.total_datarefs
    }

    pub fn command_count(&self) -> usize {
        self.commands.len()
    }
}

fn exec_block(
    lines: &[String],
    script: &mut XluaScript,
    datarefs: &mut DataRefStore,
    dt: f32,
    phase: f32,
) {
    let mut i = 0usize;
    let mut steps = 0usize;
    while i < lines.len() && steps < 256 {
        steps += 1;
        let line = lines[i].trim();
        if let Some(cond_rest) = line.strip_prefix("if ") {
            let cond_str = cond_rest.strip_suffix(" then").unwrap_or(cond_rest).trim();
            let cond_ok = eval_condition(cond_str, script, datarefs, dt, phase);
            // Collect branches until matching `end`
            let mut depth = 0i32;
            let mut branches: Vec<(Option<String>, Vec<String>)> = vec![(Some(cond_str.to_string()), Vec::new())];
            i += 1;
            while i < lines.len() {
                let l = lines[i].trim();
                let opens = count_block_openers(l);
                let closes = count_word(l, "end");
                if depth == 0 && l.starts_with("elseif ") {
                    let c = l["elseif ".len()..].strip_suffix(" then").unwrap_or(&l["elseif ".len()..]).trim();
                    branches.push((Some(c.to_string()), Vec::new()));
                } else if depth == 0 && l == "else" {
                    branches.push((None, Vec::new()));
                } else if depth == 0 && closes > 0 && opens == 0 {
                    i += 1;
                    break;
                } else {
                    depth = (depth + opens as i32 - closes as i32).max(0);
                    if let Some(last) = branches.last_mut() {
                        last.1.push(l.to_string());
                    }
                }
                i += 1;
            }
            for (b_idx, (b_cond, b_body)) in branches.iter().enumerate() {
                let take = match b_cond {
                    Some(c) => {
                        if b_idx == 0 {
                            cond_ok
                        } else {
                            eval_condition(c, script, datarefs, dt, phase)
                        }
                    }
                    None => true,
                };
                if take {
                    exec_block(b_body, script, datarefs, dt, phase);
                    break;
                }
            }
            continue;
        }

        if let Some((lhs, rhs)) = split_simple_assignment(line) {
            if let Some(val) = eval_expr(rhs, script, datarefs, dt, phase) {
                if let Some((base, idx_str)) = parse_indexed_var(&lhs) {
                    if let Some(dr_name) = script.var_to_dataref.get(base) {
                        let idx = eval_expr(idx_str, script, datarefs, dt, phase)
                            .unwrap_or(0.0)
                            .round() as i32;
                        datarefs.set(&format!("{dr_name}[{idx}]"), val);
                    }
                } else if let Some(dr_name) = script.var_to_dataref.get(&lhs) {
                    datarefs.set(dr_name, val);
                } else {
                    script.locals.insert(lhs, val);
                }
            }
        } else if let Some(fname) = line.strip_suffix("()") {
            let fn_name = fname.trim();
            if let Some(body) = script.functions.get(fn_name).cloned() {
                exec_block(&body, script, datarefs, dt, phase);
            }
        }
        i += 1;
    }
}

fn eval_condition(
    cond: &str,
    script: &XluaScript,
    datarefs: &DataRefStore,
    dt: f32,
    phase: f32,
) -> bool {
    let c = cond.trim();
    if let Some(pos) = c.find(" and ") {
        return eval_condition(&c[..pos], script, datarefs, dt, phase)
            && eval_condition(&c[pos + 5..], script, datarefs, dt, phase);
    }
    if let Some(pos) = c.find(" or ") {
        return eval_condition(&c[..pos], script, datarefs, dt, phase)
            || eval_condition(&c[pos + 4..], script, datarefs, dt, phase);
    }
    for (op, cmp) in [
        ("==", 0u8),
        ("~=", 1),
        ("<=", 2),
        (">=", 3),
        ("<", 4),
        (">", 5),
    ] {
        if let Some(pos) = c.find(op) {
            let l = eval_expr(&c[..pos], script, datarefs, dt, phase).unwrap_or(0.0);
            let r = eval_expr(&c[pos + op.len()..], script, datarefs, dt, phase).unwrap_or(0.0);
            return match cmp {
                0 => (l - r).abs() < 1e-4,
                1 => (l - r).abs() >= 1e-4,
                2 => l <= r,
                3 => l >= r,
                4 => l < r,
                _ => l > r,
            };
        }
    }
    eval_expr(c, script, datarefs, dt, phase)
        .map(|v| v.abs() > 1e-4)
        .unwrap_or(false)
}

fn eval_expr(
    expr: &str,
    script: &XluaScript,
    datarefs: &DataRefStore,
    dt: f32,
    phase: f32,
) -> Option<f32> {
    let s = expr.trim();
    if s.is_empty() {
        return None;
    }
    // Strip balanced outer parentheses
    if s.starts_with('(') && s.ends_with(')') && is_wrapped_parens(s) {
        return eval_expr(&s[1..s.len() - 1], script, datarefs, dt, phase);
    }
    // Addition / subtraction (top-level, right-to-left)
    if let Some((idx, op)) = find_top_level_op(s, &['+', '-']) {
        let l = eval_expr(&s[..idx], script, datarefs, dt, phase)?;
        let r = eval_expr(&s[idx + 1..], script, datarefs, dt, phase)?;
        return Some(if op == '+' { l + r } else { l - r });
    }
    // Multiplication / division
    if let Some((idx, op)) = find_top_level_op(s, &['*', '/']) {
        let l = eval_expr(&s[..idx], script, datarefs, dt, phase)?;
        let r = eval_expr(&s[idx + 1..], script, datarefs, dt, phase)?;
        return Some(if op == '*' {
            l * r
        } else if r.abs() > 1e-6 {
            l / r
        } else {
            0.0
        });
    }
    // Unary minus
    if let Some(rest) = s.strip_prefix('-') {
        return eval_expr(rest, script, datarefs, dt, phase).map(|v| -v);
    }
    // Built-in math.* calls
    if let Some(rest) = s.strip_prefix("math.") {
        if let (Some(lp), Some(rp)) = (rest.find('('), rest.rfind(')')) {
            let fname = &rest[..lp];
            let args: Vec<f32> = rest[lp + 1..rp]
                .split(',')
                .filter_map(|a| eval_expr(a, script, datarefs, dt, phase))
                .collect();
            return match (fname, args.as_slice()) {
                ("abs", [a]) => Some(a.abs()),
                ("floor", [a]) => Some(a.floor()),
                ("ceil", [a]) => Some(a.ceil()),
                ("min", [a, b]) => Some(a.min(*b)),
                ("max", [a, b]) => Some(a.max(*b)),
                _ => None,
            };
        }
    }
    if let Ok(n) = s.parse::<f32>() {
        return Some(n);
    }
    match s {
        "SIM_PERIOD" => Some(dt),
        "IN_REPLAY" => Some(0.0),
        "phase" => Some(phase),
        "true" => Some(1.0),
        "false" | "nil" => Some(0.0),
        _ => {
            if let Some((base, idx_str)) = parse_indexed_var(s) {
                if let Some(dr) = script.var_to_dataref.get(base) {
                    let idx = eval_expr(idx_str, script, datarefs, dt, phase)
                        .unwrap_or(0.0)
                        .round() as i32;
                    return Some(datarefs.get(&format!("{dr}[{idx}]")));
                }
            }
            if let Some(dr) = script.var_to_dataref.get(s) {
                Some(datarefs.get(dr))
            } else {
                script.locals.get(s).copied()
            }
        }
    }
}

fn is_wrapped_parens(s: &str) -> bool {
    let mut depth = 0i32;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && i < s.len() - 1 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

fn find_top_level_op(s: &str, ops: &[char]) -> Option<(usize, char)> {
    let mut depth = 0i32;
    let bytes = s.as_bytes();
    for i in (1..bytes.len()).rev() {
        let ch = bytes[i] as char;
        match ch {
            ')' => depth += 1,
            '(' => depth -= 1,
            c if depth == 0 && ops.contains(&c) => {
                // Avoid splitting scientific notation like 1e-5 or unary minus after operator
                let prev = bytes[i - 1] as char;
                if c == '-' && (prev == 'e' || prev == 'E' || prev == '(' || prev == '*' || prev == '/' || prev == '+' || prev == '-') {
                    continue;
                }
                return Some((i, c));
            }
            _ => {}
        }
    }
    None
}

fn strip_lua_comment(s: &str) -> &str {
    s.split("--").next().unwrap_or(s)
}

fn count_word(line: &str, word: &str) -> usize {
    line.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|&w| w == word)
        .count()
}

fn count_block_openers(line: &str) -> usize {
    count_word(line, "if")
        + count_word(line, "for")
        + count_word(line, "while")
        + count_word(line, "function")
}

fn extract_quoted_arg(s: &str) -> Option<&str> {
    let start = s.find('"')? + 1;
    let rest = &s[start..];
    let end = rest.find('"')?;
    let val = &rest[..end];
    if val.contains('/') { Some(val) } else { None }
}

fn extract_assignment_lhs(before: &str) -> Option<String> {
    let eq = before.rfind('=')?;
    let lhs = before[..eq].trim();
    let lhs = lhs.strip_prefix("local ").unwrap_or(lhs).trim();
    if !lhs.is_empty() && lhs.chars().all(|c| c.is_alphanumeric() || c == '_') {
        Some(lhs.to_string())
    } else {
        None
    }
}

fn extract_last_identifier(s: &str) -> Option<String> {
    let rp = s.rfind(')')?;
    let before = &s[..rp];
    let comma = before.rfind(',')?;
    let ident = before[comma + 1..].trim();
    if !ident.is_empty() && ident.chars().all(|c| c.is_alphanumeric() || c == '_') {
        Some(ident.to_string())
    } else {
        None
    }
}

fn parse_indexed_var(s: &str) -> Option<(&str, &str)> {
    let lb = s.find('[')?;
    let rb = s.rfind(']')?;
    if rb > lb + 1 && rb == s.len() - 1 {
        let base = s[..lb].trim();
        let idx = s[lb + 1..rb].trim();
        if !base.is_empty() && base.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Some((base, idx));
        }
    }
    None
}

fn split_simple_assignment(line: &str) -> Option<(String, &str)> {
    let eq = line.find('=')?;
    let bytes = line.as_bytes();
    if eq == 0 || bytes.get(eq + 1) == Some(&b'=') || matches!(bytes[eq - 1], b'=' | b'~' | b'<' | b'>') {
        return None;
    }
    let lhs = line[..eq].trim();
    let lhs = lhs.strip_prefix("local ").unwrap_or(lhs).trim();
    if !lhs.is_empty()
        && (lhs.chars().all(|c| c.is_alphanumeric() || c == '_')
            || parse_indexed_var(lhs).is_some())
    {
        Some((lhs.to_string(), line[eq + 1..].trim()))
    } else {
        None
    }
}
