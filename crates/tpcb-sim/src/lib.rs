use std::collections::HashMap;
use tree_sitter::{Node, Parser};

use tpcb_core::{
    AssetRegistry, BoardDef, CodeLanguage, PinKind, PinRole, Project, SimType, WireEndpoint,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PinMode {
    #[default]
    Input,
    InputPullup,
    Output,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PinState {
    pub mode: PinMode,
    /// Normalized electrical level in `0.0..=1.0` (`0.0` = LOW / 0V, `1.0` = HIGH / Logic V).
    pub level: f32,
}

#[derive(Debug, Clone)]
pub struct ComponentSimState {
    pub glow_color: [f32; 3],
    pub brightness: f32,
    pub servo_angle_deg: f32,
    pub active_label: Option<String>,
}

impl Default for ComponentSimState {
    fn default() -> Self {
        Self {
            glow_color: [0.0, 0.0, 0.0],
            brightness: 0.0,
            servo_angle_deg: 0.0,
            active_label: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SerialEntry {
    pub timestamp_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone)]
enum Expr {
    Int(i64),
    Var(String),
    BinOp {
        op: BinOpKind,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    DigitalRead(Box<Expr>),
}

#[derive(Debug, Clone, Copy)]
enum BinOpKind {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone)]
enum PrintVal {
    Str(String),
    Expr(Expr),
}

#[derive(Debug, Clone)]
enum Stmt {
    PinMode { pin: Expr, mode: PinMode },
    DigitalWrite { pin: Expr, val: Expr },
    AnalogWrite { pin: Expr, val: Expr },
    Delay { ms: Expr },
    SerialPrint { val: PrintVal, newline: bool },
    Assign { name: String, expr: Expr },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
    },
}

#[derive(Debug, Clone, Default)]
struct CompiledProgram {
    globals: HashMap<String, i64>,
    setup_stmts: Vec<Stmt>,
    loop_stmts: Vec<Stmt>,
}

pub struct SimEngine {
    pub running: bool,
    pub time_scale: f32,
    pub sim_time_ms: f64,
    pub pin_states: HashMap<u32, PinState>,
    pub component_states: HashMap<u64, ComponentSimState>,
    pub active_wires: HashMap<u64, f32>,
    pub serial_log: Vec<SerialEntry>,
    program: CompiledProgram,
    vars: HashMap<String, i64>,
    setup_done: bool,
    loop_pc: usize,
    sleep_remaining_ms: f64,
}

impl Default for SimEngine {
    fn default() -> Self {
        Self {
            running: false,
            time_scale: 1.0,
            sim_time_ms: 0.0,
            pin_states: HashMap::new(),
            component_states: HashMap::new(),
            active_wires: HashMap::new(),
            serial_log: Vec::new(),
            program: CompiledProgram::default(),
            vars: HashMap::new(),
            setup_done: false,
            loop_pc: 0,
            sleep_remaining_ms: 0.0,
        }
    }
}

impl SimEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self, project: &Project, registry: &AssetRegistry) {
        self.running = false;
        self.sim_time_ms = 0.0;
        self.pin_states.clear();
        self.component_states.clear();
        self.active_wires.clear();
        self.serial_log.clear();
        self.setup_done = false;
        self.loop_pc = 0;
        self.sleep_remaining_ms = 0.0;

        let board = registry.board(&project.scene.board_id);
        self.program = compile_source(&project.code.source, project.code.language, board);
        self.vars = self.program.globals.clone();

        if let Some(b) = board {
            for pin in &b.pins {
                let level = match pin.kind {
                    PinKind::Power => 1.0,
                    _ => 0.0,
                };
                self.pin_states.insert(
                    pin.id,
                    PinState {
                        mode: PinMode::Input,
                        level,
                    },
                );
            }
        }
        self.solve_circuit(project, registry);
    }

    pub fn start(&mut self, project: &Project, registry: &AssetRegistry) {
        if !self.setup_done && self.sim_time_ms == 0.0 {
            let board = registry.board(&project.scene.board_id);
            self.program = compile_source(&project.code.source, project.code.language, board);
            self.vars = self.program.globals.clone();
        }
        self.running = true;
    }

    pub fn toggle_play(&mut self, project: &Project, registry: &AssetRegistry) {
        if self.running {
            self.running = false;
        } else {
            self.start(project, registry);
        }
    }

    pub fn step_once(&mut self, project: &Project, registry: &AssetRegistry) {
        let was_running = self.running;
        self.running = true;
        self.sleep_remaining_ms = 0.0;
        self.update(0.05, project, registry);
        self.running = was_running;
    }

    pub fn update(&mut self, dt_real_secs: f32, project: &Project, registry: &AssetRegistry) {
        self.apply_external_inputs(project, registry);

        if !self.running {
            self.solve_circuit(project, registry);
            return;
        }

        let dt_ms = (dt_real_secs.clamp(0.0, 0.1) as f64) * 1000.0 * (self.time_scale as f64);
        let mut remaining_ms = dt_ms;

        if !self.setup_done {
            let stmts = self.program.setup_stmts.clone();
            for s in &stmts {
                let _ = self.exec_stmt(s);
            }
            self.setup_done = true;
        }

        let mut safety_ops = 0usize;
        while remaining_ms > 0.0 && safety_ops < 256 {
            safety_ops += 1;
            if self.sleep_remaining_ms > 0.0 {
                let consume = remaining_ms.min(self.sleep_remaining_ms);
                self.sleep_remaining_ms -= consume;
                self.sim_time_ms += consume;
                remaining_ms -= consume;
                if self.sleep_remaining_ms > 0.0 {
                    break;
                }
            }

            if self.program.loop_stmts.is_empty() {
                self.sim_time_ms += remaining_ms;
                break;
            }

            if self.loop_pc >= self.program.loop_stmts.len() {
                self.loop_pc = 0;
            }

            let stmt = self.program.loop_stmts[self.loop_pc].clone();
            self.loop_pc += 1;

            self.apply_external_inputs(project, registry);
            let delayed = self.exec_stmt(&stmt);
            if delayed > 0.0 {
                self.sleep_remaining_ms += delayed;
            }

            // Prevent zero-delay infinite loops from starving frame budget
            if self.loop_pc >= self.program.loop_stmts.len() && self.sleep_remaining_ms == 0.0 {
                self.sleep_remaining_ms = 10.0;
            }
        }

        self.solve_circuit(project, registry);
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> f64 {
        match stmt {
            Stmt::PinMode { pin, mode } => {
                let pin_id = self.eval_expr(pin) as u32;
                let entry = self.pin_states.entry(pin_id).or_default();
                entry.mode = *mode;
                if *mode == PinMode::InputPullup {
                    entry.level = 1.0;
                }
                0.0
            }
            Stmt::DigitalWrite { pin, val } => {
                let pin_id = self.eval_expr(pin) as u32;
                let v = self.eval_expr(val);
                let entry = self.pin_states.entry(pin_id).or_default();
                entry.mode = PinMode::Output;
                entry.level = if v != 0 { 1.0 } else { 0.0 };
                0.0
            }
            Stmt::AnalogWrite { pin, val } => {
                let pin_id = self.eval_expr(pin) as u32;
                let v = self.eval_expr(val).clamp(0, 255) as f32 / 255.0;
                let entry = self.pin_states.entry(pin_id).or_default();
                entry.mode = PinMode::Output;
                entry.level = v;
                0.0
            }
            Stmt::Delay { ms } => (self.eval_expr(ms).max(1)) as f64,
            Stmt::SerialPrint { val, newline } => {
                let rendered = match val {
                    PrintVal::Str(s) => s.clone(),
                    PrintVal::Expr(e) => self.eval_expr(e).to_string(),
                };
                let ts = self.sim_time_ms as u64;
                if !*newline
                    && let Some(last) = self.serial_log.last_mut()
                {
                    last.text.push_str(&rendered);
                } else {
                    if self.serial_log.len() >= 400 {
                        self.serial_log.remove(0);
                    }
                    self.serial_log.push(SerialEntry {
                        timestamp_ms: ts,
                        text: rendered,
                    });
                }
                0.0
            }
            Stmt::Assign { name, expr } => {
                let v = self.eval_expr(expr);
                self.vars.insert(name.clone(), v);
                0.0
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let mut total_delay = 0.0;
                let branch = if self.eval_expr(cond) != 0 {
                    then_body
                } else {
                    else_body
                };
                for sub in branch {
                    total_delay += self.exec_stmt(sub);
                }
                total_delay
            }
        }
    }

    fn eval_expr(&self, expr: &Expr) -> i64 {
        match expr {
            Expr::Int(v) => *v,
            Expr::Var(name) => *self.vars.get(name).unwrap_or(&0),
            Expr::DigitalRead(pin_expr) => {
                let pin_id = self.eval_expr(pin_expr) as u32;
                let level = self
                    .pin_states
                    .get(&pin_id)
                    .map(|p| p.level)
                    .unwrap_or(0.0);
                if level >= 0.5 { 1 } else { 0 }
            }
            Expr::BinOp { op, lhs, rhs } => {
                let l = self.eval_expr(lhs);
                let r = self.eval_expr(rhs);
                match op {
                    BinOpKind::Add => l.wrapping_add(r),
                    BinOpKind::Sub => l.wrapping_sub(r),
                    BinOpKind::Mul => l.wrapping_mul(r),
                    BinOpKind::Div => {
                        if r != 0 {
                            l / r
                        } else {
                            0
                        }
                    }
                    BinOpKind::Mod => {
                        if r != 0 {
                            l % r
                        } else {
                            0
                        }
                    }
                    BinOpKind::Eq => i64::from(l == r),
                    BinOpKind::Ne => i64::from(l != r),
                    BinOpKind::Lt => i64::from(l < r),
                    BinOpKind::Le => i64::from(l <= r),
                    BinOpKind::Gt => i64::from(l > r),
                    BinOpKind::Ge => i64::from(l >= r),
                }
            }
        }
    }

    fn apply_external_inputs(&mut self, project: &Project, registry: &AssetRegistry) {
        let Some(board) = registry.board(&project.scene.board_id) else {
            return;
        };

        // Reset input pins to pullup (1.0) or floating/low (0.0) before applying button closures
        for bp in &board.pins {
            if let Some(ps) = self.pin_states.get_mut(&bp.id) {
                match bp.kind {
                    PinKind::Power => ps.level = 1.0,
                    PinKind::Ground => ps.level = 0.0,
                    _ => match ps.mode {
                        PinMode::InputPullup => ps.level = 1.0,
                        PinMode::Input => ps.level = 0.0,
                        PinMode::Output => {}
                    },
                }
            }
        }

        // Propagate pressed buttons bridging two pins
        for comp in &project.scene.components {
            let Some(def) = registry.component(&comp.comp_id) else {
                continue;
            };
            if def.sim.kind != SimType::Button || !comp.pressed {
                continue;
            }
            let ep_a = WireEndpoint::ComponentPin {
                instance_id: comp.instance_id,
                pin_id: "a".to_string(),
            };
            let ep_b = WireEndpoint::ComponentPin {
                instance_id: comp.instance_id,
                pin_id: "b".to_string(),
            };
            let pins_a = connected_board_pins(&ep_a, project);
            let pins_b = connected_board_pins(&ep_b, project);

            let mut bridge_has_gnd = false;
            let mut bridge_has_pwr = false;
            for &pid in pins_a.iter().chain(pins_b.iter()) {
                if let Some(bp) = board.find_pin(pid) {
                    if bp.kind == PinKind::Ground {
                        bridge_has_gnd = true;
                    } else if bp.kind == PinKind::Power {
                        bridge_has_pwr = true;
                    }
                }
            }

            for &pid in pins_a.iter().chain(pins_b.iter()) {
                if let Some(ps) = self.pin_states.get_mut(&pid)
                    && ps.mode != PinMode::Output
                {
                    if bridge_has_gnd {
                        ps.level = 0.0;
                    } else if bridge_has_pwr {
                        ps.level = 1.0;
                    }
                }
            }
        }
    }

    pub fn solve_circuit(&mut self, project: &Project, registry: &AssetRegistry) {
        self.component_states.clear();
        self.active_wires.clear();

        let Some(board) = registry.board(&project.scene.board_id) else {
            return;
        };

        // Build endpoint potentials through wires + passive resistors + closed buttons
        let mut adj: HashMap<WireEndpoint, Vec<WireEndpoint>> = HashMap::new();
        for w in &project.scene.wires {
            adj.entry(w.from.clone()).or_default().push(w.to.clone());
            adj.entry(w.to.clone()).or_default().push(w.from.clone());
        }
        // Bridge across resistors, pressed buttons, and interactive perfboard holes where leads sit
        for comp in &project.scene.components {
            if let Some(def) = registry.component(&comp.comp_id) {
                // Electrically connect each through-hole component lead to its underlying 2.54mm perfboard hole
                for pin in &def.pins {
                    if let Some(anchor) = def.pin_anchor(pin)
                        && anchor.pos[1] < 0.0015
                    {
                        let wp = comp.world_pin_pos(anchor.position());
                        let hx = (wp.x / 0.00254).round() as i32;
                        let hz = (wp.z / 0.00254).round() as i32;
                        let hole_ep = WireEndpoint::PerfboardHole { hx, hz };
                        let pin_ep = WireEndpoint::ComponentPin {
                            instance_id: comp.instance_id,
                            pin_id: pin.id.clone(),
                        };
                        adj.entry(pin_ep.clone()).or_default().push(hole_ep.clone());
                        adj.entry(hole_ep).or_default().push(pin_ep);
                    }
                }

                let bridge = def.sim.kind == SimType::Resistor
                    || (def.sim.kind == SimType::Button && comp.pressed);
                if bridge && def.pins.len() >= 2 {
                    let p0 = WireEndpoint::ComponentPin {
                        instance_id: comp.instance_id,
                        pin_id: def.pins[0].id.clone(),
                    };
                    let p1 = WireEndpoint::ComponentPin {
                        instance_id: comp.instance_id,
                        pin_id: def.pins[1].id.clone(),
                    };
                    adj.entry(p0.clone()).or_default().push(p1.clone());
                    adj.entry(p1).or_default().push(p0);
                }
            }
        }

        let endpoint_level = |start: &WireEndpoint| -> Option<f32> {
            let mut visited = std::collections::HashSet::new();
            let mut stack = vec![start.clone()];
            visited.insert(start.clone());
            let mut driven: Option<f32> = None;

            while let Some(curr) = stack.pop() {
                if let WireEndpoint::BoardPin { pin_id } = &curr
                    && let Some(bp) = board.find_pin(*pin_id)
                {
                    let lvl = match bp.kind {
                        PinKind::Power => Some(1.0),
                        PinKind::Ground => Some(0.0),
                        _ => self.pin_states.get(pin_id).map(|ps| ps.level),
                    };
                    if let Some(l) = lvl {
                        driven = Some(driven.map_or(l, |prev: f32| prev.max(l)));
                    }
                }
                if let Some(neighbors) = adj.get(&curr) {
                    for n in neighbors {
                        if visited.insert(n.clone()) {
                            stack.push(n.clone());
                        }
                    }
                }
            }
            driven
        };

        // Mark active wires for 3D signal pulse visualization
        for w in &project.scene.wires {
            let lvl = endpoint_level(&w.from).unwrap_or(0.0);
            if lvl > 0.05 {
                self.active_wires.insert(w.id, lvl);
            }
        }

        // Update component visual states
        for comp in &project.scene.components {
            let Some(def) = registry.component(&comp.comp_id) else {
                continue;
            };
            let mut state = ComponentSimState::default();

            let pin_lvl = |pin_id: &str| -> Option<f32> {
                endpoint_level(&WireEndpoint::ComponentPin {
                    instance_id: comp.instance_id,
                    pin_id: pin_id.to_string(),
                })
            };

            match def.sim.kind {
                SimType::Led => {
                    let anode = def
                        .pins
                        .iter()
                        .find(|p| p.role == PinRole::Anode)
                        .and_then(|p| pin_lvl(&p.id))
                        .unwrap_or(0.0);
                    let cathode_opt = def
                        .pins
                        .iter()
                        .find(|p| p.role == PinRole::Cathode)
                        .and_then(|p| pin_lvl(&p.id));

                    // Require cathode wired to low/GND (<= 0.25) for closed circuit
                    let diff = match cathode_opt {
                        Some(cath) if anode > cath + 0.1 => (anode - cath).clamp(0.0, 1.0),
                        _ => 0.0,
                    };
                    state.brightness = diff * def.sim.glow_intensity;
                    state.glow_color = def.sim.color;
                    if state.brightness > 0.05 {
                        state.active_label =
                            Some(format!("ON ({:.0}%)", state.brightness * 100.0));
                    }
                }
                SimType::RgbLed => {
                    let cath = pin_lvl("cathode");
                    if let Some(c) = cath
                        && c < 0.3
                    {
                        let r = (pin_lvl("r").unwrap_or(0.0) - c).clamp(0.0, 1.0);
                        let g = (pin_lvl("g").unwrap_or(0.0) - c).clamp(0.0, 1.0);
                        let b = (pin_lvl("b").unwrap_or(0.0) - c).clamp(0.0, 1.0);
                        let max_ch = r.max(g).max(b);
                        if max_ch > 0.05 {
                            state.brightness = max_ch;
                            state.glow_color = [r, g, b];
                            state.active_label = Some(format!(
                                "RGB({:.0},{:.0},{:.0})",
                                r * 255.0,
                                g * 255.0,
                                b * 255.0
                            ));
                        }
                    }
                }
                SimType::Servo => {
                    let vcc = pin_lvl("vcc").unwrap_or(0.0);
                    let gnd = pin_lvl("gnd");
                    let pwm = pin_lvl("pwm").unwrap_or(0.0);
                    if vcc > 0.5 && gnd.is_some_and(|g| g < 0.25) {
                        state.servo_angle_deg = (pwm * 180.0).clamp(0.0, 180.0);
                        state.brightness = 0.25;
                        state.glow_color = def.sim.color;
                        state.active_label = Some(format!("{:.0}°", state.servo_angle_deg));
                    }
                }
                SimType::Display => {
                    let vcc = pin_lvl("vcc").unwrap_or(0.0);
                    let gnd = pin_lvl("gnd");
                    if vcc > 0.5 && gnd.is_some_and(|g| g < 0.25) {
                        state.brightness = 0.65;
                        state.glow_color = def.sim.color;
                        state.active_label = Some("OLED I2C READY".to_string());
                    }
                }
                SimType::Button if comp.pressed => {
                    state.brightness = 0.7;
                    state.glow_color = [0.25, 0.85, 0.45];
                    state.active_label = Some("PRESSED".to_string());
                }
                _ => {}
            }

            self.component_states.insert(comp.instance_id, state);
        }
    }
}

fn connected_board_pins(start: &WireEndpoint, project: &Project) -> Vec<u32> {
    let mut out = Vec::new();
    for w in &project.scene.wires {
        if &w.from == start
            && let WireEndpoint::BoardPin { pin_id } = w.to
        {
            out.push(pin_id);
        } else if &w.to == start
            && let WireEndpoint::BoardPin { pin_id } = w.from
        {
            out.push(pin_id);
        }
    }
    out
}

fn compile_source(
    source: &str,
    language: CodeLanguage,
    board: Option<&BoardDef>,
) -> CompiledProgram {
    let mut prog = CompiledProgram::default();

    // Seed built-in Arduino & Board pin constants
    prog.globals.insert("HIGH".to_string(), 1);
    prog.globals.insert("LOW".to_string(), 0);
    prog.globals.insert("LED_BUILTIN".to_string(), 2);

    if let Some(b) = board {
        for pin in &b.pins {
            prog.globals.insert(pin.name.clone(), pin.id as i64);
            prog.globals
                .insert(format!("GPIO{}", pin.id), pin.id as i64);
            prog.globals.insert(format!("D{}", pin.id), pin.id as i64);
        }
    }

    if language == CodeLanguage::MicroPython {
        compile_python_ast(source, &mut prog);
    } else {
        compile_c_ast(source, &mut prog);
    }

    prog
}

fn compile_c_ast(source: &str, prog: &mut CompiledProgram) {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_c::LANGUAGE.into())
        .is_err()
    {
        return;
    }
    let Some(tree) = parser.parse(source, None) else {
        return;
    };
    let root = tree.root_node();
    let bytes = source.as_bytes();

    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        match child.kind() {
            "preproc_def" => {
                if let Some(name_node) = child.child_by_field_name("name")
                    && let Some(val_node) = child.child_by_field_name("value")
                    && let Ok(name) = name_node.utf8_text(bytes)
                    && let Ok(val_txt) = val_node.utf8_text(bytes)
                    && let Ok(v) = val_txt.trim().parse::<i64>()
                {
                    prog.globals.insert(name.trim().to_string(), v);
                }
            }
            "declaration" => {
                extract_c_declaration(child, bytes, &mut prog.globals, None);
            }
            "function_definition" => {
                let fn_name = extract_function_name(child, bytes).unwrap_or_default();
                if let Some(body) = child.child_by_field_name("body") {
                    let mut stmts = Vec::new();
                    parse_c_compound(body, bytes, &prog.globals, &mut stmts);
                    if fn_name == "setup" {
                        prog.setup_stmts = stmts;
                    } else if fn_name == "loop" {
                        prog.loop_stmts = stmts;
                    }
                }
            }
            _ => {}
        }
    }
}

fn extract_function_name<'a>(func_node: Node<'a>, bytes: &'a [u8]) -> Option<&'a str> {
    let decl = func_node.child_by_field_name("declarator")?;
    if let Some(inner) = decl.child_by_field_name("declarator") {
        inner.utf8_text(bytes).ok()
    } else {
        decl.utf8_text(bytes).ok()
    }
}

fn extract_c_declaration(
    decl_node: Node<'_>,
    bytes: &[u8],
    globals: &mut HashMap<String, i64>,
    mut out_stmts: Option<&mut Vec<Stmt>>,
) {
    let mut cursor = decl_node.walk();
    for child in decl_node.children(&mut cursor) {
        if child.kind() == "init_declarator" {
            let Some(name_node) = child.child_by_field_name("declarator") else {
                continue;
            };
            let Some(val_node) = child.child_by_field_name("value") else {
                continue;
            };
            let Ok(name) = name_node.utf8_text(bytes) else {
                continue;
            };
            let expr = parse_c_expr(val_node, bytes);
            if let Some(stmts) = out_stmts.as_deref_mut() {
                stmts.push(Stmt::Assign {
                    name: name.trim().to_string(),
                    expr,
                });
            } else if let Expr::Int(v) = expr {
                globals.insert(name.trim().to_string(), v);
            } else if let Expr::Var(ref k) = expr
                && let Some(&v) = globals.get(k)
            {
                globals.insert(name.trim().to_string(), v);
            }
        }
    }
}

fn parse_c_compound(
    block: Node<'_>,
    bytes: &[u8],
    globals: &HashMap<String, i64>,
    out: &mut Vec<Stmt>,
) {
    let mut dummy_globals = globals.clone();
    let mut cursor = block.walk();
    for child in block.children(&mut cursor) {
        parse_c_stmt(child, bytes, &mut dummy_globals, out);
    }
}

fn parse_c_stmt(
    node: Node<'_>,
    bytes: &[u8],
    globals: &mut HashMap<String, i64>,
    out: &mut Vec<Stmt>,
) {
    match node.kind() {
        "compound_statement" => {
            let mut cursor = node.walk();
            for c in node.children(&mut cursor) {
                parse_c_stmt(c, bytes, globals, out);
            }
        }
        "declaration" => {
            extract_c_declaration(node, bytes, globals, Some(out));
        }
        "expression_statement" => {
            if let Some(expr_node) = node.named_child(0) {
                parse_c_expr_stmt(expr_node, bytes, out);
            }
        }
        "if_statement" => {
            let cond = node
                .child_by_field_name("condition")
                .map(|c| {
                    if c.kind() == "parenthesized_expression"
                        && let Some(inner) = c.named_child(0)
                    {
                        parse_c_expr(inner, bytes)
                    } else {
                        parse_c_expr(c, bytes)
                    }
                })
                .unwrap_or(Expr::Int(0));

            let mut then_body = Vec::new();
            if let Some(conseq) = node.child_by_field_name("consequence") {
                parse_c_stmt(conseq, bytes, globals, &mut then_body);
            }

            let mut else_body = Vec::new();
            if let Some(alt) = node.child_by_field_name("alternative") {
                if alt.kind() == "else_clause" {
                    let mut c = alt.walk();
                    for sub in alt.named_children(&mut c) {
                        parse_c_stmt(sub, bytes, globals, &mut else_body);
                    }
                } else {
                    parse_c_stmt(alt, bytes, globals, &mut else_body);
                }
            }

            out.push(Stmt::If {
                cond,
                then_body,
                else_body,
            });
        }
        _ => {}
    }
}

fn parse_c_expr_stmt(node: Node<'_>, bytes: &[u8], out: &mut Vec<Stmt>) {
    match node.kind() {
        "assignment_expression" => {
            if let Some(lhs) = node.child_by_field_name("left")
                && let Some(rhs) = node.child_by_field_name("right")
                && let Ok(name) = lhs.utf8_text(bytes)
            {
                out.push(Stmt::Assign {
                    name: name.trim().to_string(),
                    expr: parse_c_expr(rhs, bytes),
                });
            }
        }
        "call_expression" => {
            let Some(fn_node) = node.child_by_field_name("function") else {
                return;
            };
            let Some(args_node) = node.child_by_field_name("arguments") else {
                return;
            };
            let Ok(fn_txt) = fn_node.utf8_text(bytes) else {
                return;
            };
            let fn_name = fn_txt.trim();

            let mut args = Vec::new();
            let mut cursor = args_node.walk();
            for arg in args_node.named_children(&mut cursor) {
                args.push(arg);
            }

            match fn_name {
                "pinMode" if args.len() >= 2 => {
                    let pin = parse_c_expr(args[0], bytes);
                    let mode_txt = args[1].utf8_text(bytes).unwrap_or("").trim();
                    let mode = match mode_txt {
                        "OUTPUT" => PinMode::Output,
                        "INPUT_PULLUP" => PinMode::InputPullup,
                        _ => PinMode::Input,
                    };
                    out.push(Stmt::PinMode { pin, mode });
                }
                "digitalWrite" if args.len() >= 2 => {
                    out.push(Stmt::DigitalWrite {
                        pin: parse_c_expr(args[0], bytes),
                        val: parse_c_expr(args[1], bytes),
                    });
                }
                "analogWrite" if args.len() >= 2 => {
                    out.push(Stmt::AnalogWrite {
                        pin: parse_c_expr(args[0], bytes),
                        val: parse_c_expr(args[1], bytes),
                    });
                }
                "delay" if !args.is_empty() => {
                    out.push(Stmt::Delay {
                        ms: parse_c_expr(args[0], bytes),
                    });
                }
                "Serial.println" | "Serial.print" | "printf" if !args.is_empty() => {
                    let newline = fn_name != "Serial.print";
                    let first = args[0];
                    let val = if first.kind() == "string_literal" {
                        let raw = first.utf8_text(bytes).unwrap_or("");
                        PrintVal::Str(raw.trim_matches('"').replace("\\n", ""))
                    } else {
                        PrintVal::Expr(parse_c_expr(first, bytes))
                    };
                    out.push(Stmt::SerialPrint { val, newline });
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn parse_c_expr(node: Node<'_>, bytes: &[u8]) -> Expr {
    match node.kind() {
        "number_literal" => {
            let txt = node.utf8_text(bytes).unwrap_or("0").trim();
            if let Some(hex) = txt.strip_prefix("0x").or_else(|| txt.strip_prefix("0X")) {
                Expr::Int(i64::from_str_radix(hex, 16).unwrap_or(0))
            } else {
                Expr::Int(txt.parse::<i64>().unwrap_or(0))
            }
        }
        "identifier" => {
            let txt = node.utf8_text(bytes).unwrap_or("").trim();
            Expr::Var(txt.to_string())
        }
        "parenthesized_expression" => node
            .named_child(0)
            .map(|inner| parse_c_expr(inner, bytes))
            .unwrap_or(Expr::Int(0)),
        "call_expression" => {
            if let Some(f) = node.child_by_field_name("function")
                && f.utf8_text(bytes).ok() == Some("digitalRead")
                && let Some(args) = node.child_by_field_name("arguments")
                && let Some(first) = args.named_child(0)
            {
                return Expr::DigitalRead(Box::new(parse_c_expr(first, bytes)));
            }
            Expr::Int(0)
        }
        "binary_expression" => {
            let lhs = node
                .child_by_field_name("left")
                .map(|n| parse_c_expr(n, bytes))
                .unwrap_or(Expr::Int(0));
            let rhs = node
                .child_by_field_name("right")
                .map(|n| parse_c_expr(n, bytes))
                .unwrap_or(Expr::Int(0));
            let op_txt = node
                .child_by_field_name("operator")
                .and_then(|n| n.utf8_text(bytes).ok())
                .unwrap_or("+");
            let op = match op_txt {
                "+" => BinOpKind::Add,
                "-" => BinOpKind::Sub,
                "*" => BinOpKind::Mul,
                "/" => BinOpKind::Div,
                "%" => BinOpKind::Mod,
                "==" => BinOpKind::Eq,
                "!=" => BinOpKind::Ne,
                "<" => BinOpKind::Lt,
                "<=" => BinOpKind::Le,
                ">" => BinOpKind::Gt,
                ">=" => BinOpKind::Ge,
                _ => BinOpKind::Add,
            };
            Expr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            }
        }
        _ => {
            let txt = node.utf8_text(bytes).unwrap_or("").trim();
            if let Ok(v) = txt.parse::<i64>() {
                Expr::Int(v)
            } else if !txt.is_empty() {
                Expr::Var(txt.to_string())
            } else {
                Expr::Int(0)
            }
        }
    }
}

fn compile_python_ast(source: &str, prog: &mut CompiledProgram) {
    // Lightweight MicroPython line/AST interpreter supporting Pin(N, Pin.OUT), led.value(1/0), sleep_ms(ms), print()
    let mut parser = Parser::new();
    let _ = parser.set_language(&tree_sitter_python::LANGUAGE.into());
    let _ = parser.parse(source, None);

    let mut pin_vars: HashMap<String, i64> = HashMap::new();
    let mut in_loop = false;

    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with("while True") || trimmed.starts_with("while 1") {
            in_loop = true;
            continue;
        }
        let target = if in_loop && (raw_line.starts_with(' ') || raw_line.starts_with('\t')) {
            &mut prog.loop_stmts
        } else {
            in_loop = false;
            &mut prog.setup_stmts
        };

        // Match `led = Pin(2, Pin.OUT)`
        if let Some((lhs, rhs)) = trimmed.split_once('=')
            && rhs.trim().starts_with("Pin(")
        {
            let var_name = lhs.trim().to_string();
            let inside = rhs.trim().trim_start_matches("Pin(").trim_end_matches(')');
            let parts: Vec<_> = inside.split(',').collect();
            if let Some(p_str) = parts.first()
                && let Ok(pin_num) = p_str.trim().parse::<i64>()
            {
                pin_vars.insert(var_name, pin_num);
                target.push(Stmt::PinMode {
                    pin: Expr::Int(pin_num),
                    mode: PinMode::Output,
                });
            }
            continue;
        }

        // Match `led.value(1)` / `led.on()` / `led.off()`
        if let Some((obj, call)) = trimmed.split_once('.')
            && let Some(&pin_num) = pin_vars.get(obj.trim())
        {
            if call.starts_with("on()") {
                target.push(Stmt::DigitalWrite {
                    pin: Expr::Int(pin_num),
                    val: Expr::Int(1),
                });
            } else if call.starts_with("off()") {
                target.push(Stmt::DigitalWrite {
                    pin: Expr::Int(pin_num),
                    val: Expr::Int(0),
                });
            } else if let Some(val_str) = call.strip_prefix("value(").and_then(|s| s.strip_suffix(')'))
                && let Ok(v) = val_str.trim().parse::<i64>()
            {
                target.push(Stmt::DigitalWrite {
                    pin: Expr::Int(pin_num),
                    val: Expr::Int(v),
                });
            }
            continue;
        }

        if let Some(ms_str) = trimmed
            .strip_prefix("sleep_ms(")
            .or_else(|| trimmed.strip_prefix("time.sleep_ms("))
            .and_then(|s| s.strip_suffix(')'))
            && let Ok(ms) = ms_str.trim().parse::<i64>()
        {
            target.push(Stmt::Delay { ms: Expr::Int(ms) });
        } else if let Some(sec_str) = trimmed
            .strip_prefix("sleep(")
            .or_else(|| trimmed.strip_prefix("time.sleep("))
            .and_then(|s| s.strip_suffix(')'))
            && let Ok(sec) = sec_str.trim().parse::<f64>()
        {
            target.push(Stmt::Delay {
                ms: Expr::Int((sec * 1000.0) as i64),
            });
        } else if let Some(msg) = trimmed
            .strip_prefix("print(")
            .and_then(|s| s.strip_suffix(')'))
        {
            target.push(Stmt::SerialPrint {
                val: PrintVal::Str(msg.trim().trim_matches('"').trim_matches('\'').to_string()),
                newline: true,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_blink_simulation_toggles_led() {
        let temp_dir = std::env::temp_dir().join("tpcb_sim_test_assets");
        let registry = AssetRegistry::load_or_init(PathBuf::from(&temp_dir)).unwrap();
        let proj = Project::starter_blink();

        let mut sim = SimEngine::new();
        sim.reset(&proj, &registry);
        sim.start(&proj, &registry);

        // Advance 100ms -> first digitalWrite(LED_PIN, HIGH) has executed, waiting in delay(500)
        sim.update(0.1, &proj, &registry);
        let led_id = proj.scene.components[0].instance_id;
        assert!(
            sim.component_states[&led_id].brightness > 0.8,
            "LED should be ON during first 500ms"
        );
        assert!(!sim.serial_log.is_empty());

        // Advance 500ms -> enters second half of loop: digitalWrite(LED_PIN, LOW)
        sim.time_scale = 10.0;
        sim.update(0.05, &proj, &registry);
        assert!(
            sim.component_states[&led_id].brightness < 0.1,
            "LED should be OFF during second 500ms"
        );
    }
}
