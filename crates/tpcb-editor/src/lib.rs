pub mod transpile;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, ScrollArea, TextEdit, Ui};
use tree_sitter::{Node, Parser};

use tpcb_core::{BoardDef, CodeFile, CodeLanguage};
use tpcb_sim::SerialEntry;

pub use transpile::convert_code;

pub struct EditorAction {
    pub toggle_run: bool,
    pub step_once: bool,
    pub reset_sim: bool,
    pub toggle_popout: bool,
    pub language_changed: bool,
}

pub struct CodeEditorState {
    pub filter_serial: String,
    pub auto_scroll_serial: bool,
}

impl Default for CodeEditorState {
    fn default() -> Self {
        Self {
            filter_serial: String::new(),
            auto_scroll_serial: true,
        }
    }
}

impl CodeEditorState {
    pub fn show_editor(
        &mut self,
        ui: &mut Ui,
        code: &mut CodeFile,
        board: Option<&BoardDef>,
        sim_running: bool,
        is_popout: bool,
    ) -> EditorAction {
        let mut action = EditorAction {
            toggle_run: false,
            step_once: false,
            reset_sim: false,
            toggle_popout: false,
            language_changed: false,
        };

        // Editor Top Bar
        ui.horizontal(|ui| {
            let run_label = if sim_running { "Pause" } else { "Run" };
            let run_btn = egui::Button::new(
                egui::RichText::new(run_label)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(if sim_running {
                Color32::from_rgb(190, 115, 35)
            } else {
                Color32::from_rgb(52, 132, 76)
            });

            if ui.add(run_btn).on_hover_text("Start / pause simulation (Space)").clicked() {
                action.toggle_run = true;
            }
            if ui.button("Step").on_hover_text("Single simulation step").clicked() {
                action.step_once = true;
            }
            if ui.button("Reset").on_hover_text("Reset simulation state").clicked() {
                action.reset_sim = true;
            }

            ui.separator();

            let combo_id = if is_popout {
                "editor_lang_combo_popout"
            } else {
                "editor_lang_combo"
            };
            let prev_lang = code.language;
            egui::ComboBox::from_id_salt(combo_id)
                .selected_text(code.language.display_name())
                .show_ui(ui, |ui| {
                    for lang in [
                        CodeLanguage::ArduinoCpp,
                        CodeLanguage::MicroPython,
                        CodeLanguage::Rust,
                    ] {
                        if ui
                            .selectable_value(&mut code.language, lang, lang.display_name())
                            .changed()
                        {
                            code.filename = lang.default_filename().to_string();
                            code.source = convert_code(&code.source, prev_lang, lang);
                            action.language_changed = true;
                        }
                    }
                });

            // Quick Autocomplete / Pin Insertion menu
            if let Some(b) = board {
                ui.menu_button("Insert Pin", |ui| {
                    ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for pin in &b.pins {
                            let label = format!("{} (ID {})", pin.name, pin.id);
                            if ui.button(label).clicked() {
                                match code.language {
                                    CodeLanguage::ArduinoCpp => {
                                        code.source.push_str(&format!("\n// {}\ndigitalWrite({}, HIGH);\n", pin.name, pin.id));
                                    }
                                    CodeLanguage::MicroPython => {
                                        code.source.push_str(&format!("\n# {}\ndigital_write({}, 1)\n", pin.name, pin.id));
                                    }
                                    CodeLanguage::Rust => {
                                        code.source.push_str(&format!("\n// {}\ndigital_write({}, HIGH);\n", pin.name, pin.id));
                                    }
                                }
                                ui.close();
                            }
                        }
                    });
                });
            }

            // Contextual autocomplete suggestion chips for current last token
            let suggestions = suggest_completions(&code.source, board);
            if !suggestions.is_empty() {
                ui.separator();
                ui.label(egui::RichText::new("Autocomplete:").small().weak());
                for sug in suggestions.into_iter().take(4) {
                    if ui
                        .small_button(egui::RichText::new(&sug).monospace().color(Color32::from_rgb(130, 195, 255)))
                        .clicked()
                    {
                        apply_completion(&mut code.source, &sug);
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (btn_lbl, tip) = if is_popout {
                    ("Dock", "Return code editor to main dock")
                } else {
                    ("Pop Out", "Open code editor in a separate window")
                };
                if ui.button(btn_lbl).on_hover_text(tip).clicked() {
                    action.toggle_popout = true;
                }
            });
        });

        ui.separator();

        let lang = code.language;
        let line_count = code.source.lines().count().max(1);
        let scroll_id = if is_popout {
            "code_editor_scroll_popout"
        } else {
            "code_editor_scroll"
        };

        ScrollArea::vertical()
            .id_salt(scroll_id)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    // Line numbers gutter
                    let mut nums = String::new();
                    for i in 1..=line_count {
                        if i > 1 {
                            nums.push('\n');
                        }
                        nums.push_str(&format!("{i:>3}"));
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(nums)
                                .font(FontId::new(11.5, FontFamily::Monospace))
                                .color(Color32::from_rgb(95, 102, 114)),
                        )
                        .selectable(false),
                    );

                    ui.separator();

                    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
                        let mut job = highlight_with_treesitter(text.as_str(), lang);
                        job.wrap.max_width = wrap_width;
                        ui.fonts_mut(|f| f.layout_job(job))
                    };

                    ui.add_sized(
                        ui.available_size(),
                        TextEdit::multiline(&mut code.source)
                            .font(FontId::new(11.5, FontFamily::Monospace))
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .lock_focus(true)
                            .layouter(&mut layouter),
                    );
                });
            });

        action
    }

    pub fn show_serial_monitor(&mut self, ui: &mut Ui, entries: &[SerialEntry], clear_req: &mut bool) {
        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.add(
                TextEdit::singleline(&mut self.filter_serial)
                    .hint_text("Filter serial output...")
                    .desired_width(140.0),
            );
            ui.checkbox(&mut self.auto_scroll_serial, "Auto-scroll");
            if ui.button("Clear").clicked() {
                *clear_req = true;
            }
        });
        ui.separator();

        let filter_lc = self.filter_serial.to_lowercase();
        ScrollArea::vertical()
            .id_salt("serial_monitor_scroll")
            .auto_shrink([false, false])
            .stick_to_bottom(self.auto_scroll_serial)
            .show(ui, |ui| {
                if entries.is_empty() {
                    ui.label(
                        egui::RichText::new("No serial output yet. Press Run or Space.")
                            .italics()
                            .weak(),
                    );
                    return;
                }
                for entry in entries {
                    if !filter_lc.is_empty() && !entry.text.to_lowercase().contains(&filter_lc) {
                        continue;
                    }
                    let secs = entry.timestamp_ms as f64 / 1000.0;
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("[{secs:06.2}s]"))
                                .monospace()
                                .color(Color32::from_rgb(110, 145, 185)),
                        );
                        ui.label(
                            egui::RichText::new(&entry.text)
                                .monospace()
                                .color(Color32::from_rgb(215, 230, 215)),
                        );
                    });
                }
            });
    }
}

fn suggest_completions(source: &str, board: Option<&BoardDef>) -> Vec<String> {
    let last_word = source
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next_back()
        .unwrap_or("");
    if last_word.len() < 2 {
        return Vec::new();
    }
    let prefix = last_word.to_lowercase();
    let mut candidates = vec![
        "pinMode".to_string(),
        "digitalWrite".to_string(),
        "digitalRead".to_string(),
        "analogWrite".to_string(),
        "delay".to_string(),
        "Serial.println".to_string(),
        "INPUT_PULLUP".to_string(),
        "OUTPUT".to_string(),
        "HIGH".to_string(),
        "LOW".to_string(),
    ];
    if let Some(b) = board {
        for p in &b.pins {
            candidates.push(p.name.clone());
        }
    }
    candidates
        .into_iter()
        .filter(|c| c.to_lowercase().starts_with(&prefix) && c != last_word)
        .collect()
}

fn apply_completion(source: &mut String, completion: &str) {
    let trim_len = source
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .map(char::len_utf8)
        .sum::<usize>();
    let keep = source.len().saturating_sub(trim_len);
    source.truncate(keep);
    source.push_str(completion);
}

pub fn highlight_with_treesitter(code: &str, lang: CodeLanguage) -> LayoutJob {
    let font_id = FontId::new(11.5, FontFamily::Monospace);
    let default_fmt = TextFormat {
        font_id: font_id.clone(),
        color: Color32::from_rgb(212, 212, 212),
        ..Default::default()
    };

    let mut parser = Parser::new();
    let ts_lang = match lang {
        CodeLanguage::ArduinoCpp => tree_sitter_c::LANGUAGE.into(),
        CodeLanguage::MicroPython => tree_sitter_python::LANGUAGE.into(),
        CodeLanguage::Rust => tree_sitter_rust::LANGUAGE.into(),
    };

    if parser.set_language(&ts_lang).is_err() {
        let mut job = LayoutJob::default();
        job.append(code, 0.0, default_fmt);
        return job;
    }

    let Some(tree) = parser.parse(code, None) else {
        let mut job = LayoutJob::default();
        job.append(code, 0.0, default_fmt);
        return job;
    };

    let mut spans = Vec::new();
    collect_leaf_spans(tree.root_node(), code.as_bytes(), &mut spans);

    let mut job = LayoutJob::default();
    let mut cursor = 0usize;

    for (start, end, color) in spans {
        if start > cursor && start <= code.len() {
            job.append(&code[cursor..start], 0.0, default_fmt.clone());
        }
        if end > start && end <= code.len() {
            job.append(
                &code[start..end],
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color,
                    ..Default::default()
                },
            );
            cursor = end;
        }
    }

    if cursor < code.len() {
        job.append(&code[cursor..], 0.0, default_fmt);
    }

    job
}

fn collect_leaf_spans(node: Node<'_>, bytes: &[u8], out: &mut Vec<(usize, usize, Color32)>) {
    let kind = node.kind();
    // Atomic nodes like strings and comments should be colored as a whole
    if kind.contains("comment") {
        out.push((
            node.start_byte(),
            node.end_byte(),
            Color32::from_rgb(106, 153, 85),
        ));
        return;
    }
    if kind.contains("string") || kind == "char_literal" {
        out.push((
            node.start_byte(),
            node.end_byte(),
            Color32::from_rgb(206, 145, 120),
        ));
        return;
    }

    if node.child_count() == 0 {
        let txt = node.utf8_text(bytes).unwrap_or("");
        let color = classify_token_color(kind, node.parent().map(|p| p.kind()), txt);
        out.push((node.start_byte(), node.end_byte(), color));
        return;
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_leaf_spans(child, bytes, out);
    }
}

fn classify_token_color(kind: &str, parent_kind: Option<&str>, txt: &str) -> Color32 {
    if kind.contains("number") || kind == "integer" || kind == "float" {
        return Color32::from_rgb(181, 206, 168);
    }
    if kind == "primitive_type" || kind == "type_identifier" {
        return Color32::from_rgb(78, 201, 176);
    }
    if matches!(
        txt,
        "void"
            | "int"
            | "const"
            | "if"
            | "else"
            | "for"
            | "while"
            | "return"
            | "fn"
            | "let"
            | "mut"
            | "pub"
            | "def"
            | "from"
            | "import"
            | "True"
            | "False"
    ) {
        return Color32::from_rgb(86, 156, 214);
    }
    if txt.starts_with('#') {
        return Color32::from_rgb(197, 134, 192);
    }
    if matches!(
        txt,
        "HIGH" | "LOW" | "OUTPUT" | "INPUT" | "INPUT_PULLUP" | "LED_BUILTIN"
    ) || txt.starts_with("GPIO")
    {
        return Color32::from_rgb(79, 193, 255);
    }
    if matches!(
        txt,
        "pinMode" | "digitalWrite" | "digitalRead" | "analogWrite" | "delay" | "Serial" | "println" | "print" | "sleep_ms"
    ) || parent_kind == Some("call_expression")
    {
        return Color32::from_rgb(220, 220, 170);
    }
    Color32::from_rgb(212, 212, 212)
}
