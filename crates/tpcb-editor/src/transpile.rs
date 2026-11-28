use std::collections::HashMap;
use tpcb_core::CodeLanguage;

#[derive(Debug, Clone)]
enum IrStmt {
    Comment(String),
    Blank,
    ConstDecl { name: String, value: String },
    VarDecl { name: String, value: String },
    Assign { name: String, value: String },
    SerialBegin(String),
    PinMode { pin: String, mode: String },
    DigitalWrite { pin: String, val: String },
    AnalogWrite { pin: String, val: String },
    DelayMs(String),
    Print { text: String, is_literal: bool, newline: bool },
    If {
        cond: String,
        then_body: Vec<IrStmt>,
        else_body: Vec<IrStmt>,
    },
    Raw(String),
}

#[derive(Debug, Clone, Default)]
struct IrProgram {
    header_comments: Vec<String>,
    consts: Vec<(String, String)>,
    setup: Vec<IrStmt>,
    loop_body: Vec<IrStmt>,
}

/// Translates existing user firmware code between Arduino C/C++, MicroPython, and Embedded Rust,
/// preserving constants, pin configuration, digital/analog I/O, delays, serial output, `if/else`
/// blocks, and comments.
pub fn convert_code(source: &str, from: CodeLanguage, to: CodeLanguage) -> String {
    if from == to {
        return source.to_string();
    }
    let ir = match from {
        CodeLanguage::ArduinoCpp => parse_arduino(source),
        CodeLanguage::MicroPython => parse_python(source),
        CodeLanguage::Rust => parse_rust(source),
    };
    match to {
        CodeLanguage::ArduinoCpp => emit_arduino(&ir),
        CodeLanguage::MicroPython => emit_python(&ir),
        CodeLanguage::Rust => emit_rust(&ir),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// PARSERS -> IR
// ─────────────────────────────────────────────────────────────────────────────

fn parse_arduino(source: &str) -> IrProgram {
    let mut prog = IrProgram::default();
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;
    let mut seen_code = false;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        i += 1;
        if trimmed.is_empty() {
            continue;
        }
        if let Some(c) = trimmed.strip_prefix("//") {
            if !seen_code {
                prog.header_comments.push(c.trim().to_string());
            } else {
                prog.setup.push(IrStmt::Comment(c.trim().to_string()));
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#define ") {
            let mut parts = rest.split_whitespace();
            if let (Some(name), Some(val)) = (parts.next(), parts.next()) {
                seen_code = true;
                prog.consts.push((name.to_string(), val.to_string()));
            }
            continue;
        }
        if (trimmed.starts_with("const ") || trimmed.starts_with("int "))
            && trimmed.contains('=')
            && !trimmed.contains('(')
        {
            if let Some((lhs, rhs)) = trimmed.split_once('=') {
                let name = lhs.split_whitespace().last().unwrap_or("").trim();
                let val = rhs.trim().trim_end_matches(';').trim();
                if !name.is_empty() {
                    seen_code = true;
                    prog.consts.push((name.to_string(), val.to_string()));
                }
            }
            continue;
        }
        if trimmed.starts_with("void setup") {
            seen_code = true;
            prog.setup.extend(parse_brace_block(&lines, &mut i, CodeLanguage::ArduinoCpp));
            continue;
        }
        if trimmed.starts_with("void loop") {
            seen_code = true;
            prog.loop_body.extend(parse_brace_block(&lines, &mut i, CodeLanguage::ArduinoCpp));
            continue;
        }
    }
    prog
}

fn parse_rust(source: &str) -> IrProgram {
    let mut prog = IrProgram::default();
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;
    let mut seen_code = false;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        i += 1;
        if trimmed.is_empty() || trimmed.starts_with("use ") {
            continue;
        }
        if let Some(c) = trimmed.strip_prefix("//") {
            if !seen_code {
                prog.header_comments.push(c.trim().to_string());
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("const ")
            && let Some((lhs, rhs)) = rest.split_once('=')
        {
            let name = lhs.split(':').next().unwrap_or("").trim();
            let val = rhs.trim().trim_end_matches(';').trim();
            if !name.is_empty() {
                seen_code = true;
                prog.consts.push((name.to_string(), val.to_string()));
            }
            continue;
        }
        if trimmed.starts_with("fn main") {
            seen_code = true;
            let body = parse_brace_block(&lines, &mut i, CodeLanguage::Rust);
            // Split setup vs `loop { ... }` inside fn main
            let mut idx = 0usize;
            while idx < body.len() {
                if let IrStmt::Raw(ref r) = body[idx]
                    && r == "__LOOP_MARKER__"
                {
                    prog.loop_body.extend_from_slice(&body[idx + 1..]);
                    break;
                }
                prog.setup.push(body[idx].clone());
                idx += 1;
            }
            continue;
        }
    }
    prog
}

fn parse_brace_block(lines: &[&str], idx: &mut usize, lang: CodeLanguage) -> Vec<IrStmt> {
    let mut out = Vec::new();
    while *idx < lines.len() {
        let trimmed = lines[*idx].trim();
        *idx += 1;

        if trimmed == "}" {
            break;
        }
        if trimmed.is_empty() {
            out.push(IrStmt::Blank);
            continue;
        }
        if let Some(c) = trimmed.strip_prefix("//") {
            out.push(IrStmt::Comment(c.trim().to_string()));
            continue;
        }
        if lang == CodeLanguage::Rust && (trimmed == "loop {" || trimmed.starts_with("loop {")) {
            out.push(IrStmt::Raw("__LOOP_MARKER__".to_string()));
            let loop_stmts = parse_brace_block(lines, idx, lang);
            out.extend(loop_stmts);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("if ")
            && let Some(cond_raw) = rest.strip_suffix('{')
        {
            let cond = normalize_expr_to_ir(cond_raw.trim().trim_start_matches('(').trim_end_matches(')'), &HashMap::new());
            let mut then_body = Vec::new();
            let mut else_body = Vec::new();
            let mut in_else = false;
            while *idx < lines.len() {
                let lt = lines[*idx].trim();
                *idx += 1;
                if lt == "} else {" || lt.starts_with("} else {") {
                    in_else = true;
                    continue;
                }
                if lt == "}" {
                    break;
                }
                if lt.is_empty() {
                    continue;
                }
                let stmt = parse_c_or_rust_stmt(lt, lang);
                if in_else {
                    else_body.push(stmt);
                } else {
                    then_body.push(stmt);
                }
            }
            out.push(IrStmt::If {
                cond,
                then_body,
                else_body,
            });
            continue;
        }
        out.push(parse_c_or_rust_stmt(trimmed, lang));
    }
    out
}

fn parse_c_or_rust_stmt(trimmed: &str, lang: CodeLanguage) -> IrStmt {
    let s = trimmed.trim().trim_end_matches(';').trim();
    if let Some(c) = s.strip_prefix("//") {
        return IrStmt::Comment(c.trim().to_string());
    }
    if let Some(inner) = s.strip_prefix("Serial.begin(").and_then(|x| x.strip_suffix(')')) {
        return IrStmt::SerialBegin(inner.trim().to_string());
    }
    if let Some(inner) = s
        .strip_prefix("pinMode(")
        .or_else(|| s.strip_prefix("pin_mode("))
        .and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        return IrStmt::PinMode {
            pin: a.trim().to_string(),
            mode: b.trim().to_string(),
        };
    }
    if let Some(inner) = s
        .strip_prefix("digitalWrite(")
        .or_else(|| s.strip_prefix("digital_write("))
        .and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        return IrStmt::DigitalWrite {
            pin: a.trim().to_string(),
            val: normalize_expr_to_ir(b, &HashMap::new()),
        };
    }
    if let Some(inner) = s
        .strip_prefix("analogWrite(")
        .or_else(|| s.strip_prefix("analog_write("))
        .and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        return IrStmt::AnalogWrite {
            pin: a.trim().to_string(),
            val: normalize_expr_to_ir(b, &HashMap::new()),
        };
    }
    if let Some(inner) = s
        .strip_prefix("delay(")
        .or_else(|| s.strip_prefix("delay_ms("))
        .and_then(|x| x.strip_suffix(')'))
    {
        return IrStmt::DelayMs(inner.trim().to_string());
    }
    if let Some(inner) = s
        .strip_prefix("Serial.println(")
        .or_else(|| s.strip_prefix("Serial.print("))
        .or_else(|| s.strip_prefix("println!("))
        .or_else(|| s.strip_prefix("print!("))
        .and_then(|x| x.strip_suffix(')'))
    {
        let newline = s.starts_with("Serial.println") || s.starts_with("println!");
        let m = inner.trim();
        if m.starts_with('"') && m.ends_with('"') && m.len() >= 2 && !m[1..m.len() - 1].contains('"') {
            return IrStmt::Print {
                text: m[1..m.len() - 1].to_string(),
                is_literal: true,
                newline,
            };
        }
        if let Some((fmt, arg)) = m.split_once(',')
            && fmt.contains("{}")
        {
            return IrStmt::Print {
                text: normalize_expr_to_ir(arg, &HashMap::new()),
                is_literal: false,
                newline,
            };
        }
        return IrStmt::Print {
            text: normalize_expr_to_ir(m, &HashMap::new()),
            is_literal: false,
            newline,
        };
    }
    if lang == CodeLanguage::Rust
        && let Some(rest) = s.strip_prefix("let ")
        && let Some((lhs, rhs)) = rest.split_once('=')
    {
        let name = lhs
            .trim()
            .trim_start_matches("mut ")
            .split(':')
            .next()
            .unwrap_or("")
            .trim();
        return IrStmt::VarDecl {
            name: name.to_string(),
            value: normalize_expr_to_ir(rhs, &HashMap::new()),
        };
    }
    if lang == CodeLanguage::ArduinoCpp
        && (s.starts_with("int ") || s.starts_with("const int ") || s.starts_with("bool "))
        && let Some((lhs, rhs)) = s.split_once('=')
    {
        let name = lhs.split_whitespace().last().unwrap_or("").trim();
        return if s.starts_with("const ") {
            IrStmt::ConstDecl {
                name: name.to_string(),
                value: normalize_expr_to_ir(rhs, &HashMap::new()),
            }
        } else {
            IrStmt::VarDecl {
                name: name.to_string(),
                value: normalize_expr_to_ir(rhs, &HashMap::new()),
            }
        };
    }
    if let Some((lhs, rhs)) = s.split_once('=')
        && !lhs.contains('(')
    {
        return IrStmt::Assign {
            name: lhs.trim().to_string(),
            value: normalize_expr_to_ir(rhs, &HashMap::new()),
        };
    }
    IrStmt::Raw(s.to_string())
}

fn parse_python(source: &str) -> IrProgram {
    let mut prog = IrProgram::default();
    let mut pin_vars: HashMap<String, String> = HashMap::new();
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;
    let mut seen_code = false;
    let mut in_loop = false;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        let indent = raw.len() - raw.trim_start().len();
        i += 1;

        if trimmed.is_empty() {
            if in_loop {
                prog.loop_body.push(IrStmt::Blank);
            }
            continue;
        }
        if trimmed.starts_with("from ") || trimmed.starts_with("import ") {
            continue;
        }
        if let Some(c) = trimmed.strip_prefix('#') {
            if !seen_code {
                prog.header_comments.push(c.trim().to_string());
            } else if in_loop {
                prog.loop_body.push(IrStmt::Comment(c.trim().to_string()));
            } else {
                prog.setup.push(IrStmt::Comment(c.trim().to_string()));
            }
            continue;
        }
        if trimmed.starts_with("while True") || trimmed.starts_with("while 1") {
            seen_code = true;
            in_loop = true;
            continue;
        }
        if indent == 0 {
            in_loop = false;
        }

        // Top-level constant e.g. `LED_PIN = 2`
        if !in_loop
            && let Some((lhs, rhs)) = trimmed.split_once('=')
            && !lhs.contains('(')
            && !rhs.trim().starts_with("Pin(")
            && rhs.trim().chars().all(|c| c.is_ascii_digit() || c == '-')
            && !rhs.trim().is_empty()
        {
            seen_code = true;
            prog.consts.push((lhs.trim().to_string(), rhs.trim().to_string()));
            continue;
        }

        seen_code = true;
        let target = if in_loop {
            &mut prog.loop_body
        } else {
            &mut prog.setup
        };

        if let Some(cond_s) = trimmed.strip_prefix("if ").and_then(|x| x.strip_suffix(':')) {
            let cond = normalize_expr_to_ir(cond_s, &pin_vars);
            let mut then_body = Vec::new();
            let mut else_body = Vec::new();
            while i < lines.len() {
                let l = lines[i];
                let lt = l.trim();
                let li = l.len() - l.trim_start().len();
                if lt.is_empty() {
                    i += 1;
                    continue;
                }
                if li <= indent {
                    break;
                }
                then_body.push(parse_python_stmt(lt, &mut pin_vars));
                i += 1;
            }
            if i < lines.len() && lines[i].trim() == "else:" {
                let else_indent = lines[i].len() - lines[i].trim_start().len();
                i += 1;
                while i < lines.len() {
                    let l = lines[i];
                    let lt = l.trim();
                    let li = l.len() - l.trim_start().len();
                    if lt.is_empty() {
                        i += 1;
                        continue;
                    }
                    if li <= else_indent {
                        break;
                    }
                    else_body.push(parse_python_stmt(lt, &mut pin_vars));
                    i += 1;
                }
            }
            target.push(IrStmt::If {
                cond,
                then_body,
                else_body,
            });
            continue;
        }

        target.push(parse_python_stmt(trimmed, &mut pin_vars));
    }

    prog
}

fn parse_python_stmt(trimmed: &str, pin_vars: &mut HashMap<String, String>) -> IrStmt {
    if let Some(c) = trimmed.strip_prefix('#') {
        return IrStmt::Comment(c.trim().to_string());
    }
    if let Some((lhs, rhs)) = trimmed.split_once('=')
        && rhs.trim().starts_with("Pin(")
    {
        let var = lhs.trim().to_string();
        let inside = rhs.trim().trim_start_matches("Pin(").trim_end_matches(')');
        let pin = inside.split(',').next().unwrap_or("2").trim().to_string();
        let mode = if inside.contains("PULL_UP") {
            "INPUT_PULLUP"
        } else if inside.contains("Pin.IN") {
            "INPUT"
        } else {
            "OUTPUT"
        };
        pin_vars.insert(var, pin.clone());
        return IrStmt::PinMode {
            pin,
            mode: mode.to_string(),
        };
    }
    if let Some(inner) = trimmed
        .strip_prefix("pin_mode(")
        .or_else(|| trimmed.strip_prefix("pinMode("))
        .and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        return IrStmt::PinMode {
            pin: a.trim().to_string(),
            mode: b.trim().to_string(),
        };
    }
    if let Some(inner) = trimmed
        .strip_prefix("digital_write(")
        .or_else(|| trimmed.strip_prefix("digitalWrite("))
        .and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        return IrStmt::DigitalWrite {
            pin: a.trim().to_string(),
            val: normalize_expr_to_ir(b, pin_vars),
        };
    }
    if let Some(inner) = trimmed
        .strip_prefix("analog_write(")
        .or_else(|| trimmed.strip_prefix("analogWrite("))
        .and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        return IrStmt::AnalogWrite {
            pin: a.trim().to_string(),
            val: normalize_expr_to_ir(b, pin_vars),
        };
    }
    if let Some((obj, call)) = trimmed.split_once('.')
        && let Some(pin) = pin_vars.get(obj.trim()).cloned()
    {
        if call.starts_with("on()") {
            return IrStmt::DigitalWrite {
                pin,
                val: "HIGH".to_string(),
            };
        }
        if call.starts_with("off()") {
            return IrStmt::DigitalWrite {
                pin,
                val: "LOW".to_string(),
            };
        }
        if let Some(v) = call.strip_prefix("value(").and_then(|x| x.strip_suffix(')')) {
            let v_norm = match v.trim() {
                "1" | "True" => "HIGH".to_string(),
                "0" | "False" => "LOW".to_string(),
                other => normalize_expr_to_ir(other, pin_vars),
            };
            return IrStmt::DigitalWrite { pin, val: v_norm };
        }
        if let Some(v) = call.strip_prefix("duty(").and_then(|x| x.strip_suffix(')')) {
            return IrStmt::AnalogWrite {
                pin,
                val: normalize_expr_to_ir(v, pin_vars),
            };
        }
    }
    if let Some(inner) = trimmed
        .strip_prefix("sleep_ms(")
        .or_else(|| trimmed.strip_prefix("time.sleep_ms("))
        .and_then(|x| x.strip_suffix(')'))
    {
        return IrStmt::DelayMs(inner.trim().to_string());
    }
    if let Some(inner) = trimmed
        .strip_prefix("sleep(")
        .or_else(|| trimmed.strip_prefix("time.sleep("))
        .and_then(|x| x.strip_suffix(')'))
        && let Ok(sec) = inner.trim().parse::<f64>()
    {
        return IrStmt::DelayMs(((sec * 1000.0).round() as i64).to_string());
    }
    if let Some(inner) = trimmed.strip_prefix("print(").and_then(|x| x.strip_suffix(')')) {
        let m = inner.trim();
        if ((m.starts_with('"') && m.ends_with('"')) || (m.starts_with('\'') && m.ends_with('\'')))
            && m.len() >= 2
        {
            return IrStmt::Print {
                text: m[1..m.len() - 1].to_string(),
                is_literal: true,
                newline: true,
            };
        }
        return IrStmt::Print {
            text: normalize_expr_to_ir(m, pin_vars),
            is_literal: false,
            newline: true,
        };
    }
    if let Some((lhs, rhs)) = trimmed.split_once('=')
        && !lhs.contains('(')
        && !lhs.ends_with(['!', '=', '<', '>'])
    {
        return IrStmt::VarDecl {
            name: lhs.trim().to_string(),
            value: normalize_expr_to_ir(rhs, pin_vars),
        };
    }
    IrStmt::Raw(trimmed.to_string())
}

fn normalize_expr_to_ir(raw: &str, pin_vars: &HashMap<String, String>) -> String {
    let mut s = raw.trim().to_string();
    // Replace `pin_obj.value()` with `digitalRead(PIN)`
    for (var, pin) in pin_vars {
        let needle = format!("{var}.value()");
        if s.contains(&needle) {
            s = s.replace(&needle, &format!("digitalRead({pin})"));
        }
    }
    s = s.replace("digital_read(", "digitalRead(");
    s
}

// ─────────────────────────────────────────────────────────────────────────────
// EMITTERS (IR -> Target Language)
// ─────────────────────────────────────────────────────────────────────────────

fn emit_arduino(prog: &IrProgram) -> String {
    let mut out = String::new();
    for c in &prog.header_comments {
        out.push_str(&format!("// {c}\n"));
    }
    for (name, val) in &prog.consts {
        out.push_str(&format!("const int {name} = {val};\n"));
    }
    if !prog.header_comments.is_empty() || !prog.consts.is_empty() {
        out.push('\n');
    }

    out.push_str("void setup() {\n");
    let has_serial = prog.setup.iter().any(|s| matches!(s, IrStmt::SerialBegin(_)));
    if !has_serial {
        out.push_str("    Serial.begin(115200);\n");
    }
    for s in &prog.setup {
        emit_arduino_stmt(s, 1, &mut out);
    }
    out.push_str("}\n\nvoid loop() {\n");
    for s in &prog.loop_body {
        emit_arduino_stmt(s, 1, &mut out);
    }
    out.push_str("}\n");
    out
}

fn emit_arduino_stmt(stmt: &IrStmt, indent: usize, out: &mut String) {
    let pad = "    ".repeat(indent);
    match stmt {
        IrStmt::Blank => out.push('\n'),
        IrStmt::Comment(c) => out.push_str(&format!("{pad}// {c}\n")),
        IrStmt::ConstDecl { name, value } => out.push_str(&format!("{pad}const int {name} = {value};\n")),
        IrStmt::VarDecl { name, value } => out.push_str(&format!("{pad}int {name} = {value};\n")),
        IrStmt::Assign { name, value } => out.push_str(&format!("{pad}{name} = {value};\n")),
        IrStmt::SerialBegin(baud) => out.push_str(&format!("{pad}Serial.begin({baud});\n")),
        IrStmt::PinMode { pin, mode } => out.push_str(&format!("{pad}pinMode({pin}, {mode});\n")),
        IrStmt::DigitalWrite { pin, val } => out.push_str(&format!("{pad}digitalWrite({pin}, {val});\n")),
        IrStmt::AnalogWrite { pin, val } => out.push_str(&format!("{pad}analogWrite({pin}, {val});\n")),
        IrStmt::DelayMs(ms) => out.push_str(&format!("{pad}delay({ms});\n")),
        IrStmt::Print { text, is_literal, newline } => {
            let fn_name = if *newline { "Serial.println" } else { "Serial.print" };
            if *is_literal {
                out.push_str(&format!("{pad}{fn_name}(\"{text}\");\n"));
            } else {
                out.push_str(&format!("{pad}{fn_name}({text});\n"));
            }
        }
        IrStmt::If { cond, then_body, else_body } => {
            out.push_str(&format!("{pad}if ({cond}) {{\n"));
            for s in then_body {
                emit_arduino_stmt(s, indent + 1, out);
            }
            if else_body.is_empty() {
                out.push_str(&format!("{pad}}}\n"));
            } else {
                out.push_str(&format!("{pad}}} else {{\n"));
                for s in else_body {
                    emit_arduino_stmt(s, indent + 1, out);
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        }
        IrStmt::Raw(r) => out.push_str(&format!("{pad}{r};\n")),
    }
}

fn emit_python(prog: &IrProgram) -> String {
    let mut out = String::new();
    for c in &prog.header_comments {
        out.push_str(&format!("# {c}\n"));
    }
    out.push_str("from machine import Pin\n");
    out.push_str("from time import sleep_ms\n\n");

    for (name, val) in &prog.consts {
        out.push_str(&format!("{name} = {val}\n"));
    }
    if !prog.consts.is_empty() {
        out.push('\n');
    }

    // Create idiomatic Pin objects for pins configured via pinMode in setup
    let mut pin_objs: HashMap<String, String> = HashMap::new();
    for s in &prog.setup {
        if let IrStmt::PinMode { pin, mode } = s {
            let obj_name = format!("pin_{}", pin.to_lowercase());
            let py_mode = match mode.as_str() {
                "INPUT_PULLUP" => "Pin.IN, Pin.PULL_UP",
                "INPUT" => "Pin.IN",
                _ => "Pin.OUT",
            };
            pin_objs.insert(pin.clone(), obj_name.clone());
            out.push_str(&format!("{obj_name} = Pin({pin}, {py_mode})\n"));
        } else if !matches!(s, IrStmt::SerialBegin(_)) {
            emit_python_stmt(s, 0, &pin_objs, &mut out);
        }
    }

    if !prog.loop_body.is_empty() {
        out.push_str("\nwhile True:\n");
        for s in &prog.loop_body {
            emit_python_stmt(s, 1, &pin_objs, &mut out);
        }
    }
    out
}

fn expr_to_python(expr: &str, pin_objs: &HashMap<String, String>) -> String {
    let mut s = expr.trim().to_string();
    // Convert `digitalRead(PIN)` -> `pin_obj.value()` when declared, else `digital_read(PIN)`
    while let Some(pos) = s.find("digitalRead(") {
        let rest = &s[pos + "digitalRead(".len()..];
        if let Some(end) = rest.find(')') {
            let arg = rest[..end].trim();
            let repl = if let Some(obj) = pin_objs.get(arg) {
                format!("{obj}.value()")
            } else {
                format!("digital_read({arg})")
            };
            s.replace_range(pos..pos + "digitalRead(".len() + end + 1, &repl);
        } else {
            break;
        }
    }
    s = s.replace("HIGH", "1").replace("LOW", "0");
    s
}

fn emit_python_stmt(stmt: &IrStmt, indent: usize, pin_objs: &HashMap<String, String>, out: &mut String) {
    let pad = "    ".repeat(indent);
    match stmt {
        IrStmt::Blank => out.push('\n'),
        IrStmt::Comment(c) => out.push_str(&format!("{pad}# {c}\n")),
        IrStmt::ConstDecl { name, value }
        | IrStmt::VarDecl { name, value }
        | IrStmt::Assign { name, value } => {
            let v = expr_to_python(value, pin_objs);
            out.push_str(&format!("{pad}{name} = {v}\n"));
        }
        IrStmt::SerialBegin(_) => {}
        IrStmt::PinMode { pin, mode } => {
            out.push_str(&format!("{pad}pin_mode({pin}, {mode})\n"));
        }
        IrStmt::DigitalWrite { pin, val } => {
            let v = expr_to_python(val, pin_objs);
            if let Some(obj) = pin_objs.get(pin) {
                out.push_str(&format!("{pad}{obj}.value({v})\n"));
            } else {
                out.push_str(&format!("{pad}digital_write({pin}, {v})\n"));
            }
        }
        IrStmt::AnalogWrite { pin, val } => {
            let v = expr_to_python(val, pin_objs);
            out.push_str(&format!("{pad}analog_write({pin}, {v})\n"));
        }
        IrStmt::DelayMs(ms) => out.push_str(&format!("{pad}sleep_ms({ms})\n")),
        IrStmt::Print { text, is_literal, .. } => {
            if *is_literal {
                out.push_str(&format!("{pad}print(\"{text}\")\n"));
            } else {
                let v = expr_to_python(text, pin_objs);
                out.push_str(&format!("{pad}print({v})\n"));
            }
        }
        IrStmt::If { cond, then_body, else_body } => {
            let c = expr_to_python(cond, pin_objs);
            out.push_str(&format!("{pad}if {c}:\n"));
            if then_body.is_empty() {
                out.push_str(&format!("{pad}    pass\n"));
            } else {
                for s in then_body {
                    emit_python_stmt(s, indent + 1, pin_objs, out);
                }
            }
            if !else_body.is_empty() {
                out.push_str(&format!("{pad}else:\n"));
                for s in else_body {
                    emit_python_stmt(s, indent + 1, pin_objs, out);
                }
            }
        }
        IrStmt::Raw(r) => out.push_str(&format!("{pad}{r}\n")),
    }
}

fn emit_rust(prog: &IrProgram) -> String {
    let mut out = String::new();
    for c in &prog.header_comments {
        out.push_str(&format!("// {c}\n"));
    }
    out.push_str("use tpcb_hal::*;\n\n");
    for (name, val) in &prog.consts {
        out.push_str(&format!("const {name}: i32 = {val};\n"));
    }
    if !prog.consts.is_empty() {
        out.push('\n');
    }

    out.push_str("fn main() {\n");
    for s in &prog.setup {
        if !matches!(s, IrStmt::SerialBegin(_)) {
            emit_rust_stmt(s, 1, &mut out);
        }
    }
    if !prog.loop_body.is_empty() {
        out.push_str("\n    loop {\n");
        for s in &prog.loop_body {
            emit_rust_stmt(s, 2, &mut out);
        }
        out.push_str("    }\n");
    }
    out.push_str("}\n");
    out
}

fn expr_to_rust(expr: &str) -> String {
    expr.trim().replace("digitalRead(", "digital_read(")
}

fn emit_rust_stmt(stmt: &IrStmt, indent: usize, out: &mut String) {
    let pad = "    ".repeat(indent);
    match stmt {
        IrStmt::Blank => out.push('\n'),
        IrStmt::Comment(c) => out.push_str(&format!("{pad}// {c}\n")),
        IrStmt::ConstDecl { name, value } => {
            let v = expr_to_rust(value);
            out.push_str(&format!("{pad}const {name}: i32 = {v};\n"));
        }
        IrStmt::VarDecl { name, value } => {
            let v = expr_to_rust(value);
            out.push_str(&format!("{pad}let {name} = {v};\n"));
        }
        IrStmt::Assign { name, value } => {
            let v = expr_to_rust(value);
            out.push_str(&format!("{pad}{name} = {v};\n"));
        }
        IrStmt::SerialBegin(_) => {}
        IrStmt::PinMode { pin, mode } => out.push_str(&format!("{pad}pin_mode({pin}, {mode});\n")),
        IrStmt::DigitalWrite { pin, val } => {
            let v = expr_to_rust(val);
            out.push_str(&format!("{pad}digital_write({pin}, {v});\n"));
        }
        IrStmt::AnalogWrite { pin, val } => {
            let v = expr_to_rust(val);
            out.push_str(&format!("{pad}analog_write({pin}, {v});\n"));
        }
        IrStmt::DelayMs(ms) => out.push_str(&format!("{pad}delay_ms({ms});\n")),
        IrStmt::Print { text, is_literal, newline } => {
            let mac = if *newline { "println!" } else { "print!" };
            if *is_literal {
                out.push_str(&format!("{pad}{mac}(\"{text}\");\n"));
            } else {
                let v = expr_to_rust(text);
                out.push_str(&format!("{pad}{mac}(\"{{}}\", {v});\n"));
            }
        }
        IrStmt::If { cond, then_body, else_body } => {
            let c = expr_to_rust(cond);
            out.push_str(&format!("{pad}if {c} {{\n"));
            for s in then_body {
                emit_rust_stmt(s, indent + 1, out);
            }
            if else_body.is_empty() {
                out.push_str(&format!("{pad}}}\n"));
            } else {
                out.push_str(&format!("{pad}}} else {{\n"));
                for s in else_body {
                    emit_rust_stmt(s, indent + 1, out);
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        }
        IrStmt::Raw(r) => out.push_str(&format!("{pad}{r};\n")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpcb_core::Project;

    #[test]
    fn test_convert_blink_across_all_three_languages() {
        let arduino = Project::starter_blink().code.source;

        let py = convert_code(&arduino, CodeLanguage::ArduinoCpp, CodeLanguage::MicroPython);
        assert!(py.contains("LED_PIN = 2"), "Python should preserve LED_PIN constant:\n{py}");
        assert!(py.contains("Pin(LED_PIN, Pin.OUT)"), "Python should configure Pin.OUT:\n{py}");
        assert!(py.contains("while True:"), "Python should emit main loop:\n{py}");
        assert!(py.contains("sleep_ms(500)"), "Python should preserve delay(500):\n{py}");
        assert!(py.contains("print(\"GPIO2 -> HIGH (LED ON)\")"), "Python should preserve print:\n{py}");

        let rust = convert_code(&py, CodeLanguage::MicroPython, CodeLanguage::Rust);
        assert!(rust.contains("const LED_PIN: i32 = 2;"), "Rust should preserve LED_PIN:\n{rust}");
        assert!(rust.contains("pin_mode(LED_PIN, OUTPUT);"), "Rust should emit pin_mode:\n{rust}");
        assert!(rust.contains("digital_write(LED_PIN, HIGH);"), "Rust should emit digital_write:\n{rust}");
        assert!(rust.contains("delay_ms(500);"), "Rust should emit delay_ms:\n{rust}");
        assert!(rust.contains("println!(\"GPIO2 -> HIGH (LED ON)\");"), "Rust should emit println!:\n{rust}");

        let back_to_ino = convert_code(&rust, CodeLanguage::Rust, CodeLanguage::ArduinoCpp);
        assert!(back_to_ino.contains("const int LED_PIN = 2;"), "Arduino roundtrip const:\n{back_to_ino}");
        assert!(back_to_ino.contains("pinMode(LED_PIN, OUTPUT);"), "Arduino roundtrip pinMode:\n{back_to_ino}");
        assert!(back_to_ino.contains("digitalWrite(LED_PIN, HIGH);"), "Arduino roundtrip digitalWrite:\n{back_to_ino}");
        assert!(back_to_ino.contains("delay(500);"), "Arduino roundtrip delay:\n{back_to_ino}");
    }

    #[test]
    fn test_convert_button_if_else_preserves_logic() {
        let arduino = Project::starter_button_led().code.source;
        let py = convert_code(&arduino, CodeLanguage::ArduinoCpp, CodeLanguage::MicroPython);
        assert!(py.contains("BTN_PIN = 4"), "py:\n{py}");
        assert!(py.contains("Pin.PULL_UP"), "py:\n{py}");
        assert!(py.contains("if pressed == 0:"), "py:\n{py}");
        assert!(py.contains("else:"), "py:\n{py}");

        let rust = convert_code(&arduino, CodeLanguage::ArduinoCpp, CodeLanguage::Rust);
        assert!(rust.contains("pin_mode(BTN_PIN, INPUT_PULLUP);"), "rust:\n{rust}");
        assert!(rust.contains("let pressed = digital_read(BTN_PIN);"), "rust:\n{rust}");
        assert!(rust.contains("if pressed == LOW {"), "rust:\n{rust}");
    }
}
