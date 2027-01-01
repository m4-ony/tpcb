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
    AnalogRead(Box<Expr>),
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
    adc_max: i64,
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
            adc_max: 4095,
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
        self.adc_max = match project.scene.board_id.as_str() {
            "arduino-uno" | "arduino-nano" => 1023,
            _ => 4095,
        };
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
            Expr::AnalogRead(pin_expr) => {
                let pin_id = self.eval_expr(pin_expr) as u32;
                let level = self
                    .pin_states
                    .get(&pin_id)
                    .map(|p| p.level)
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                (level * self.adc_max as f32).round() as i64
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
            let pins_a = connected_board_pins(&ep_a, project, registry);
            let pins_b = connected_board_pins(&ep_b, project, registry);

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

        // Propagate potentiometer wiper analog voltages to connected MCU input pins
        let adj = build_netlist_adjacency(project, registry);
        for comp in &project.scene.components {
            if comp.comp_id != "potentiometer-10k" {
                continue;
            }
            let Some(wiper_lvl) =
                compute_pot_wiper_level(comp, board, &adj, &self.pin_states)
            else {
                continue;
            };
            let wiper_ep = WireEndpoint::ComponentPin {
                instance_id: comp.instance_id,
                pin_id: "wiper".to_string(),
            };
            for pid in connected_board_pins(&wiper_ep, project, registry) {
                if let Some(ps) = self.pin_states.get_mut(&pid)
                    && ps.mode != PinMode::Output
                {
                    ps.level = wiper_lvl;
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

        // Build endpoint potentials through wires + solder traces + passive resistors + closed buttons
        let adj = build_netlist_adjacency(project, registry);

        // Precompute analog wiper voltages for all potentiometers
        let mut wiper_levels: HashMap<WireEndpoint, f32> = HashMap::new();
        for comp in &project.scene.components {
            if comp.comp_id == "potentiometer-10k"
                && let Some(wl) = compute_pot_wiper_level(comp, board, &adj, &self.pin_states)
            {
                wiper_levels.insert(
                    WireEndpoint::ComponentPin {
                        instance_id: comp.instance_id,
                        pin_id: "wiper".to_string(),
                    },
                    wl,
                );
            }
        }

        let endpoint_level = |start: &WireEndpoint| -> Option<f32> {
            let mut visited = std::collections::HashSet::new();
            let mut stack = vec![start.clone()];
            visited.insert(start.clone());
            let mut driven: Option<f32> = None;

            while let Some(curr) = stack.pop() {
                if let Some(&wl) = wiper_levels.get(&curr) {
                    driven = Some(driven.map_or(wl, |prev: f32| prev.max(wl)));
                }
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
                SimType::Sensor if comp.comp_id == "potentiometer-10k" => {
                    let val = comp.value.clamp(0.0, 1.0);
                    let wiper_ep = WireEndpoint::ComponentPin {
                        instance_id: comp.instance_id,
                        pin_id: "wiper".to_string(),
                    };
                    if let Some(&wl) = wiper_levels.get(&wiper_ep) {
                        state.active_label = Some(format!(
                            "{:.0}% ({:.2}V)",
                            val * 100.0,
                            wl * board.power.logic_v
                        ));
                    } else {
                        state.active_label =
                            Some(format!("{:.0}% ({:.1}kΩ)", val * 100.0, val * 10.0));
                    }
                }
                _ => {}
            }

            self.component_states.insert(comp.instance_id, state);
        }
    }
}

fn build_netlist_adjacency(
    project: &Project,
    registry: &AssetRegistry,
) -> HashMap<WireEndpoint, Vec<WireEndpoint>> {
    let mut adj: HashMap<WireEndpoint, Vec<WireEndpoint>> = HashMap::new();
    for w in &project.scene.wires {
        adj.entry(w.from.clone()).or_default().push(w.to.clone());
        adj.entry(w.to.clone()).or_default().push(w.from.clone());
    }
    for t in &project.scene.traces {
        let a = WireEndpoint::PerfboardHole {
            hx: t.from_hx,
            hz: t.from_hz,
        };
        let b = WireEndpoint::PerfboardHole {
            hx: t.to_hx,
            hz: t.to_hz,
        };
        adj.entry(a.clone()).or_default().push(b.clone());
        adj.entry(b).or_default().push(a);
    }
    for comp in &project.scene.components {
        if let Some(def) = registry.component(&comp.comp_id) {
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
    adj
}

fn net_potential(
    start: &WireEndpoint,
    board: &BoardDef,
    adj: &HashMap<WireEndpoint, Vec<WireEndpoint>>,
    pin_states: &HashMap<u32, PinState>,
) -> Option<f32> {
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
                _ => pin_states.get(pin_id).map(|ps| ps.level),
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
}

fn compute_pot_wiper_level(
    comp: &tpcb_core::PlacedComponent,
    board: &BoardDef,
    adj: &HashMap<WireEndpoint, Vec<WireEndpoint>>,
    pin_states: &HashMap<u32, PinState>,
) -> Option<f32> {
    let vcc_ep = WireEndpoint::ComponentPin {
        instance_id: comp.instance_id,
        pin_id: "vcc".to_string(),
    };
    let gnd_ep = WireEndpoint::ComponentPin {
        instance_id: comp.instance_id,
        pin_id: "gnd".to_string(),
    };
    let v_a = net_potential(&vcc_ep, board, adj, pin_states);
    let v_b = net_potential(&gnd_ep, board, adj, pin_states);
    let val = comp.value.clamp(0.0, 1.0);
    match (v_a, v_b) {
        (Some(a), Some(b)) => Some((a * val + b * (1.0 - val)).clamp(0.0, 1.0)),
        (Some(a), None) => Some((a * val).clamp(0.0, 1.0)),
        (None, Some(b)) => Some((b * (1.0 - val)).clamp(0.0, 1.0)),
        (None, None) => None,
    }
}

fn connected_board_pins(
    start: &WireEndpoint,
    project: &Project,
    registry: &AssetRegistry,
) -> Vec<u32> {
    let mut adj: HashMap<WireEndpoint, Vec<WireEndpoint>> = HashMap::new();
    for w in &project.scene.wires {
        adj.entry(w.from.clone()).or_default().push(w.to.clone());
        adj.entry(w.to.clone()).or_default().push(w.from.clone());
    }
    for t in &project.scene.traces {
        let a = WireEndpoint::PerfboardHole {
            hx: t.from_hx,
            hz: t.from_hz,
        };
        let b = WireEndpoint::PerfboardHole {
            hx: t.to_hx,
            hz: t.to_hz,
        };
        adj.entry(a.clone()).or_default().push(b.clone());
        adj.entry(b).or_default().push(a);
    }
    for comp in &project.scene.components {
        if let Some(def) = registry.component(&comp.comp_id) {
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
        }
    }

    let mut visited = std::collections::HashSet::new();
    let mut stack = vec![start.clone()];
    visited.insert(start.clone());
    let mut out = Vec::new();
    while let Some(curr) = stack.pop() {
        if let WireEndpoint::BoardPin { pin_id } = curr {
            out.push(pin_id);
        }
        if let Some(neighbors) = adj.get(&curr) {
            for n in neighbors {
                if visited.insert(n.clone()) {
                    stack.push(n.clone());
                }
            }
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

    match language {
        CodeLanguage::MicroPython => compile_python_ast(source, &mut prog),
        CodeLanguage::Rust => compile_rust_ast(source, &mut prog),
        CodeLanguage::ArduinoCpp => compile_c_ast(source, &mut prog),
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
                && let Ok(fname) = f.utf8_text(bytes)
                && let Some(args) = node.child_by_field_name("arguments")
                && let Some(first) = args.named_child(0)
            {
                match fname.trim() {
                    "digitalRead" => {
                        return Expr::DigitalRead(Box::new(parse_c_expr(first, bytes)));
                    }
                    "analogRead" => {
                        return Expr::AnalogRead(Box::new(parse_c_expr(first, bytes)));
                    }
                    _ => {}
                }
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

fn parse_simple_expr(raw: &str, pin_vars: &HashMap<String, i64>) -> Expr {
    let s = raw.trim();
    if let Some(inner) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        return parse_simple_expr(inner, pin_vars);
    }
    for (op_str, op) in [
        ("==", BinOpKind::Eq),
        ("!=", BinOpKind::Ne),
        ("<=", BinOpKind::Le),
        (">=", BinOpKind::Ge),
        ("<", BinOpKind::Lt),
        (">", BinOpKind::Gt),
        ("+", BinOpKind::Add),
        ("-", BinOpKind::Sub),
        ("*", BinOpKind::Mul),
        ("/", BinOpKind::Div),
        ("%", BinOpKind::Mod),
    ] {
        if let Some((l, r)) = s.split_once(op_str)
            && !l.trim().is_empty()
            && !r.trim().is_empty()
        {
            return Expr::BinOp {
                op,
                lhs: Box::new(parse_simple_expr(l, pin_vars)),
                rhs: Box::new(parse_simple_expr(r, pin_vars)),
            };
        }
    }
    if let Some(inner) = s
        .strip_prefix("digital_read(")
        .or_else(|| s.strip_prefix("digitalRead("))
        .and_then(|x| x.strip_suffix(')'))
    {
        return Expr::DigitalRead(Box::new(parse_simple_expr(inner, pin_vars)));
    }
    if let Some((obj, rest)) = s.split_once('.')
        && rest.trim() == "value()"
        && let Some(&pin_num) = pin_vars.get(obj.trim())
    {
        return Expr::DigitalRead(Box::new(Expr::Int(pin_num)));
    }
    if s == "HIGH" || s == "True" || s == "true" {
        return Expr::Int(1);
    }
    if s == "LOW" || s == "False" || s == "false" {
        return Expr::Int(0);
    }
    if let Ok(v) = s.parse::<i64>() {
        return Expr::Int(v);
    }
    Expr::Var(s.to_string())
}

fn compile_python_ast(source: &str, prog: &mut CompiledProgram) {
    let mut parser = Parser::new();
    let _ = parser.set_language(&tree_sitter_python::LANGUAGE.into());
    let _ = parser.parse(source, None);

    let mut pin_vars: HashMap<String, i64> = HashMap::new();
    let mut in_loop = false;
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let raw_line = lines[i];
        let trimmed = raw_line.trim();
        let indent = raw_line.len() - raw_line.trim_start().len();
        i += 1;

        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("from ") || trimmed.starts_with("import ") {
            continue;
        }
        if trimmed.starts_with("while True") || trimmed.starts_with("while 1") {
            in_loop = true;
            continue;
        }
        if indent == 0 {
            in_loop = false;
        }

        // Top-level constant assignment `LED_PIN = 2`
        if !in_loop
            && let Some((lhs, rhs)) = trimmed.split_once('=')
            && !lhs.contains('(')
            && !rhs.trim().starts_with("Pin(")
            && !rhs.trim().starts_with("PWM(")
            && let Ok(v) = rhs.trim().parse::<i64>()
        {
            prog.globals.insert(lhs.trim().to_string(), v);
            continue;
        }

        let target = if in_loop {
            &mut prog.loop_stmts
        } else {
            &mut prog.setup_stmts
        };

        // Handle Python `if cond:` / `else:` block
        if let Some(cond_str) = trimmed.strip_prefix("if ").and_then(|s| s.strip_suffix(':')) {
            let cond = parse_simple_expr(cond_str, &pin_vars);
            let mut then_body = Vec::new();
            let mut else_body = Vec::new();
            while i < lines.len() {
                let l = lines[i];
                let lt = l.trim();
                let li = l.len() - l.trim_start().len();
                if lt.is_empty() || lt.starts_with('#') {
                    i += 1;
                    continue;
                }
                if li <= indent {
                    break;
                }
                parse_python_simple_line(lt, &prog.globals, &mut pin_vars, &mut then_body);
                i += 1;
            }
            if i < lines.len() && lines[i].trim() == "else:" {
                let else_indent = lines[i].len() - lines[i].trim_start().len();
                i += 1;
                while i < lines.len() {
                    let l = lines[i];
                    let lt = l.trim();
                    let li = l.len() - l.trim_start().len();
                    if lt.is_empty() || lt.starts_with('#') {
                        i += 1;
                        continue;
                    }
                    if li <= else_indent {
                        break;
                    }
                    parse_python_simple_line(lt, &prog.globals, &mut pin_vars, &mut else_body);
                    i += 1;
                }
            }
            target.push(Stmt::If {
                cond,
                then_body,
                else_body,
            });
            continue;
        }

        parse_python_simple_line(trimmed, &prog.globals, &mut pin_vars, target);
    }
}

fn parse_python_simple_line(
    trimmed: &str,
    globals: &HashMap<String, i64>,
    pin_vars: &mut HashMap<String, i64>,
    target: &mut Vec<Stmt>,
) {
    let resolve_pin = |tok: &str| -> Option<i64> {
        let t = tok.trim();
        t.parse::<i64>().ok().or_else(|| globals.get(t).copied())
    };

    // Match `led = Pin(2, Pin.OUT)` or `btn = Pin(BTN_PIN, Pin.IN, Pin.PULL_UP)`
    if let Some((lhs, rhs)) = trimmed.split_once('=')
        && rhs.trim().starts_with("Pin(")
    {
        let var_name = lhs.trim().to_string();
        let inside = rhs.trim().trim_start_matches("Pin(").trim_end_matches(')');
        let parts: Vec<_> = inside.split(',').collect();
        if let Some(p_str) = parts.first()
            && let Some(pin_num) = resolve_pin(p_str)
        {
            pin_vars.insert(var_name, pin_num);
            let mode = if inside.contains("PULL_UP") {
                PinMode::InputPullup
            } else if inside.contains("Pin.IN") {
                PinMode::Input
            } else {
                PinMode::Output
            };
            target.push(Stmt::PinMode {
                pin: Expr::Int(pin_num),
                mode,
            });
        }
        return;
    }

    // Match `pinMode(pin, OUTPUT)` / `digitalWrite(pin, val)` / `analogWrite(pin, val)`
    if let Some(inner) = trimmed.strip_prefix("pin_mode(").or_else(|| trimmed.strip_prefix("pinMode(")).and_then(|s| s.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        let mode = if b.contains("INPUT_PULLUP") {
            PinMode::InputPullup
        } else if b.contains("OUTPUT") {
            PinMode::Output
        } else {
            PinMode::Input
        };
        target.push(Stmt::PinMode {
            pin: parse_simple_expr(a, pin_vars),
            mode,
        });
        return;
    }
    if let Some(inner) = trimmed.strip_prefix("digital_write(").or_else(|| trimmed.strip_prefix("digitalWrite(")).and_then(|s| s.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        target.push(Stmt::DigitalWrite {
            pin: parse_simple_expr(a, pin_vars),
            val: parse_simple_expr(b, pin_vars),
        });
        return;
    }
    if let Some(inner) = trimmed.strip_prefix("analog_write(").or_else(|| trimmed.strip_prefix("analogWrite(")).and_then(|s| s.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        target.push(Stmt::AnalogWrite {
            pin: parse_simple_expr(a, pin_vars),
            val: parse_simple_expr(b, pin_vars),
        });
        return;
    }

    // Match `led.value(1)` / `led.on()` / `led.off()` / `led.duty(128)`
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
            && !val_str.trim().is_empty()
        {
            target.push(Stmt::DigitalWrite {
                pin: Expr::Int(pin_num),
                val: parse_simple_expr(val_str, pin_vars),
            });
        } else if let Some(val_str) = call.strip_prefix("duty(").and_then(|s| s.strip_suffix(')')) {
            target.push(Stmt::AnalogWrite {
                pin: Expr::Int(pin_num),
                val: parse_simple_expr(val_str, pin_vars),
            });
        }
        return;
    }

    if let Some(ms_str) = trimmed
        .strip_prefix("sleep_ms(")
        .or_else(|| trimmed.strip_prefix("time.sleep_ms("))
        .and_then(|s| s.strip_suffix(')'))
    {
        target.push(Stmt::Delay {
            ms: parse_simple_expr(ms_str, pin_vars),
        });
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
        let m = msg.trim();
        let val = if (m.starts_with('"') && m.ends_with('"')) || (m.starts_with('\'') && m.ends_with('\'')) {
            PrintVal::Str(m[1..m.len() - 1].to_string())
        } else {
            PrintVal::Expr(parse_simple_expr(m, pin_vars))
        };
        target.push(Stmt::SerialPrint { val, newline: true });
    } else if let Some((lhs, rhs)) = trimmed.split_once('=')
        && !lhs.contains('(')
        && !lhs.ends_with('!')
        && !lhs.ends_with('=')
        && !lhs.ends_with('<')
        && !lhs.ends_with('>')
    {
        target.push(Stmt::Assign {
            name: lhs.trim().to_string(),
            expr: parse_simple_expr(rhs, pin_vars),
        });
    }
}

fn compile_rust_ast(source: &str, prog: &mut CompiledProgram) {
    let pin_vars: HashMap<String, i64> = HashMap::new();
    let mut in_loop = false;
    let mut loop_depth = 0i32;
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        i += 1;
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with("use ") || trimmed.starts_with("fn main") {
            continue;
        }
        // Global `const NAME: i32 = 2;`
        if let Some(rest) = trimmed.strip_prefix("const ")
            && let Some((lhs, rhs)) = rest.split_once('=')
        {
            let name = lhs.split(':').next().unwrap_or("").trim();
            let val_s = rhs.trim().trim_end_matches(';').trim();
            if let Ok(v) = val_s.parse::<i64>() {
                prog.globals.insert(name.to_string(), v);
            }
            continue;
        }
        if trimmed.starts_with("loop {") || trimmed == "loop {" {
            in_loop = true;
            loop_depth = 1;
            continue;
        }
        if trimmed == "}" {
            if in_loop {
                loop_depth -= 1;
                if loop_depth <= 0 {
                    in_loop = false;
                }
            }
            continue;
        }

        let target = if in_loop {
            &mut prog.loop_stmts
        } else {
            &mut prog.setup_stmts
        };

        // Handle `if cond { ... } else { ... }`
        if let Some(rest) = trimmed.strip_prefix("if ")
            && let Some(cond_s) = rest.strip_suffix('{')
        {
            let cond = parse_simple_expr(cond_s, &pin_vars);
            let mut then_body = Vec::new();
            let mut else_body = Vec::new();
            let mut in_else = false;
            while i < lines.len() {
                let lt = lines[i].trim();
                i += 1;
                if lt == "} else {" {
                    in_else = true;
                    continue;
                }
                if lt == "}" {
                    break;
                }
                if in_else {
                    parse_rust_simple_line(lt, &pin_vars, &mut else_body);
                } else {
                    parse_rust_simple_line(lt, &pin_vars, &mut then_body);
                }
            }
            target.push(Stmt::If {
                cond,
                then_body,
                else_body,
            });
            continue;
        }

        parse_rust_simple_line(trimmed, &pin_vars, target);
    }
}

fn parse_rust_simple_line(trimmed: &str, pin_vars: &HashMap<String, i64>, target: &mut Vec<Stmt>) {
    let s = trimmed.trim().trim_end_matches(';').trim();
    if s.is_empty() || s.starts_with("//") {
        return;
    }
    if let Some(inner) = s.strip_prefix("pin_mode(").and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        let mode = if b.contains("INPUT_PULLUP") {
            PinMode::InputPullup
        } else if b.contains("OUTPUT") {
            PinMode::Output
        } else {
            PinMode::Input
        };
        target.push(Stmt::PinMode {
            pin: parse_simple_expr(a, pin_vars),
            mode,
        });
    } else if let Some(inner) = s.strip_prefix("digital_write(").and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        target.push(Stmt::DigitalWrite {
            pin: parse_simple_expr(a, pin_vars),
            val: parse_simple_expr(b, pin_vars),
        });
    } else if let Some(inner) = s.strip_prefix("analog_write(").and_then(|x| x.strip_suffix(')'))
        && let Some((a, b)) = inner.split_once(',')
    {
        target.push(Stmt::AnalogWrite {
            pin: parse_simple_expr(a, pin_vars),
            val: parse_simple_expr(b, pin_vars),
        });
    } else if let Some(inner) = s.strip_prefix("delay_ms(").and_then(|x| x.strip_suffix(')')) {
        target.push(Stmt::Delay {
            ms: parse_simple_expr(inner, pin_vars),
        });
    } else if let Some(inner) = s
        .strip_prefix("println!(")
        .or_else(|| s.strip_prefix("print!("))
        .and_then(|x| x.strip_suffix(')'))
    {
        let newline = s.starts_with("println!");
        let m = inner.trim();
        let val = if m.starts_with('"') && m.ends_with('"') && m.len() >= 2 {
            PrintVal::Str(m[1..m.len() - 1].to_string())
        } else if let Some((fmt, arg)) = m.split_once(',')
            && fmt.contains("{}")
        {
            PrintVal::Expr(parse_simple_expr(arg, pin_vars))
        } else {
            PrintVal::Str(m.trim_matches('"').to_string())
        };
        target.push(Stmt::SerialPrint { val, newline });
    } else if let Some(rest) = s.strip_prefix("let ")
        && let Some((lhs, rhs)) = rest.split_once('=')
    {
        let name = lhs
            .trim()
            .trim_start_matches("mut ")
            .split(':')
            .next()
            .unwrap_or("")
            .trim();
        target.push(Stmt::Assign {
            name: name.to_string(),
            expr: parse_simple_expr(rhs, pin_vars),
        });
    } else if let Some((lhs, rhs)) = s.split_once('=')
        && !lhs.contains('(')
    {
        target.push(Stmt::Assign {
            name: lhs.trim().to_string(),
            expr: parse_simple_expr(rhs, pin_vars),
        });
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

    #[test]
    fn test_rust_and_python_blink_execute_in_simulator() {
        let temp_dir = std::env::temp_dir().join("tpcb_sim_test_assets_langs");
        let registry = AssetRegistry::load_or_init(PathBuf::from(&temp_dir)).unwrap();
        let mut proj = Project::starter_blink();
        let led_id = proj.scene.components[0].instance_id;

        // Embedded Rust blink
        proj.code.language = CodeLanguage::Rust;
        proj.code.source = r#"use tpcb_hal::*;
const LED_PIN: i32 = 2;
fn main() {
    pin_mode(LED_PIN, OUTPUT);
    loop {
        digital_write(LED_PIN, HIGH);
        delay_ms(500);
        digital_write(LED_PIN, LOW);
        delay_ms(500);
    }
}
"#
        .to_string();
        let mut sim = SimEngine::new();
        sim.reset(&proj, &registry);
        sim.start(&proj, &registry);
        sim.update(0.1, &proj, &registry);
        assert!(sim.component_states[&led_id].brightness > 0.8, "Rust LED ON");

        // MicroPython blink with const pin name
        proj.code.language = CodeLanguage::MicroPython;
        proj.code.source = r#"from machine import Pin
from time import sleep_ms
LED_PIN = 2
pin_led_pin = Pin(LED_PIN, Pin.OUT)
while True:
    pin_led_pin.value(1)
    sleep_ms(500)
    pin_led_pin.value(0)
    sleep_ms(500)
"#
        .to_string();
        sim.reset(&proj, &registry);
        sim.start(&proj, &registry);
        sim.update(0.1, &proj, &registry);
        assert!(sim.component_states[&led_id].brightness > 0.8, "MicroPython LED ON");
    }

    #[test]
    fn test_potentiometer_divider_dims_led_and_analog_read() {
        let temp_dir = std::env::temp_dir().join("tpcb_sim_test_assets_pot");
        let registry = AssetRegistry::load_or_init(PathBuf::from(&temp_dir)).unwrap();
        let mut proj = Project::default();
        proj.scene.board_id = "esp32-devkit-v1".to_string();
        let pot_id = proj.scene.add_component("potentiometer-10k", "Pot", [0.02, 0.0, 0.0]);
        let led_id = proj.scene.add_component("led-red", "LED", [0.04, 0.0, 0.0]);
        // Wire 3V3 (100) -> pot.vcc, GND (102) -> pot.gnd, pot.wiper -> GPIO34 (34) & led.anode, led.cathode -> GND
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 100 },
            WireEndpoint::ComponentPin { instance_id: pot_id, pin_id: "vcc".to_string() },
            [1.0, 0.2, 0.2],
        );
        proj.scene.add_wire(
            WireEndpoint::BoardPin { pin_id: 102 },
            WireEndpoint::ComponentPin { instance_id: pot_id, pin_id: "gnd".to_string() },
            [0.2, 0.2, 0.2],
        );
        proj.scene.add_wire(
            WireEndpoint::ComponentPin { instance_id: pot_id, pin_id: "wiper".to_string() },
            WireEndpoint::BoardPin { pin_id: 34 },
            [0.2, 0.8, 0.4],
        );
        proj.scene.add_wire(
            WireEndpoint::ComponentPin { instance_id: pot_id, pin_id: "wiper".to_string() },
            WireEndpoint::ComponentPin { instance_id: led_id, pin_id: "anode".to_string() },
            [0.9, 0.7, 0.2],
        );
        proj.scene.add_wire(
            WireEndpoint::ComponentPin { instance_id: led_id, pin_id: "cathode".to_string() },
            WireEndpoint::BoardPin { pin_id: 102 },
            [0.2, 0.2, 0.2],
        );
        proj.code.language = CodeLanguage::ArduinoCpp;
        proj.code.source = r#"
const int POT_PIN = 34;
int reading = 0;
void setup() {
    pinMode(POT_PIN, INPUT);
}
void loop() {
    reading = analogRead(POT_PIN);
    delay(50);
}
"#
        .to_string();

        proj.scene.components[0].value = 0.25;
        let mut sim = SimEngine::new();
        sim.reset(&proj, &registry);
        sim.start(&proj, &registry);
        sim.update(0.1, &proj, &registry);
        assert!(
            (sim.pin_states[&34].level - 0.25).abs() < 0.02,
            "GPIO34 should receive 25% voltage divider level"
        );
        assert!(
            (sim.component_states[&led_id].brightness - 0.25).abs() < 0.05,
            "LED should dim to ~25%"
        );
        assert!(
            (sim.vars["reading"] - 1024).abs() <= 5,
            "analogRead should return ~1024 on 12-bit ESP32 ADC, got {}",
            sim.vars["reading"]
        );

        proj.scene.components[0].value = 0.90;
        sim.update(0.1, &proj, &registry);
        assert!(
            (sim.component_states[&led_id].brightness - 0.90).abs() < 0.05,
            "LED should brighten to ~90%"
        );
    }
}
