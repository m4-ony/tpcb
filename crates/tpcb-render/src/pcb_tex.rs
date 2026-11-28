use crate::mesh::TextureData;

/// Generates a 1024x1024 high-detail top PCB texture (solder mask + subtle subsurface copper traces
/// + crisp white silkscreen outlines, component designators, and exact per-pin labels) for each board.
pub fn generate_board_pcb_texture(board_id: &str) -> TextureData {
    let w = 1024u32;
    let h = 1024u32;
    let (mask_r, mask_g, mask_b, trace_r, trace_g, trace_b) = match board_id {
        "arduino-uno" => (6u8, 98u8, 110u8, 14u8, 124u8, 136u8),
        "arduino-nano" => (12u8, 64u8, 142u8, 22u8, 86u8, 172u8),
        "rp2040-pico" => (15u8, 102u8, 46u8, 26u8, 128u8, 60u8),
        "stm32-bluepill" => (12u8, 54u8, 146u8, 22u8, 76u8, 178u8),
        "waveshare-rp2040-zero" => (14u8, 70u8, 160u8, 24u8, 95u8, 190u8),
        _ => (20u8, 22u8, 25u8, 32u8, 35u8, 40u8), // ESP32 matte charcoal black
    };

    let mut canvas = PcbCanvas::new(w, h, [mask_r, mask_g, mask_b]);
    let trace_col = [trace_r, trace_g, trace_b, 255];
    let silk = [236u8, 238u8, 242u8, 255];
    let silk_dim = [180u8, 185u8, 192u8, 255];
    let gold = [226u8, 188u8, 68u8, 255];

    // Perimeter silkscreen border
    canvas.draw_rect_outline(18, 18, w as i32 - 36, h as i32 - 36, 3, silk);

    match board_id {
        "arduino-uno" => {
            // Subsurface copper routing traces from ATmega328P center-right out to headers
            for i in 0..14 {
                let y = 320 + i * 38;
                canvas.draw_hline(560, 890, y, 5, trace_col);
                canvas.draw_hline(120, 480, y, 5, trace_col);
                canvas.draw_via(480, y, 6, gold);
            }
            // Silkscreen headers & Arduino Uno markings
            canvas.draw_text(210, 120, "ARDUINO", 4, silk);
            canvas.draw_text(210, 165, "UNO R3", 5, silk);
            canvas.draw_text(800, 140, "DIGITAL PWM~", 2, silk);
            canvas.draw_text(96, 390, "POWER", 2, silk);
            canvas.draw_text(96, 690, "ANALOG IN", 2, silk);
            canvas.draw_text(455, 895, "ICSP", 2, silk);
            canvas.draw_text(245, 510, "ON", 2, silk_dim);
            canvas.draw_text(245, 545, "TX", 2, silk_dim);
            canvas.draw_text(245, 580, "RX", 2, silk_dim);
            canvas.draw_text(245, 615, "L", 2, silk_dim);

            let pwr_lbls = ["3V3", "5V", "GND", "GND", "VIN"];
            for (i, lbl) in pwr_lbls.iter().enumerate() {
                canvas.draw_text(118, 456 + (i as i32) * 38, lbl, 2, silk);
            }
            for i in 0..6 {
                canvas.draw_text(118, 684 + i * 38, &format!("A{i}"), 2, silk);
            }
            for idx in 0..6 {
                let d = 13 - idx;
                canvas.draw_text(828, 380 + idx * 38, &format!("D{d}"), 2, silk);
            }
            for idx in 0..8 {
                let d = 7 - idx;
                canvas.draw_text(828, 646 + idx * 38, &format!("D{d}"), 2, silk);
            }
        }
        "rp2040-pico" => {
            for i in 0..15 {
                let y = 148 + i * 50;
                canvas.draw_hline(140, 420, y, 4, trace_col);
                canvas.draw_hline(604, 884, y, 4, trace_col);
            }
            canvas.draw_text(355, 380, "RASPBERRY PI", 2, silk);
            canvas.draw_text(405, 412, "PICO", 3, silk);
            canvas.draw_text(410, 695, "BOOTSEL", 2, silk);
            canvas.draw_text(445, 945, "DEBUG", 2, silk_dim);
            let left = ["GP0","GP1","GND","GP2","GP3","GP4","GP5","GND","GP6","GP7","GP8","GP9","G10","G11","G12"];
            let right = ["VBS","VSY","GND","3V3","G28","G27","G26","G25","G22","G21","G20","G19","G18","G17","G16"];
            for i in 0..15 {
                let y = 140 + (i as i32) * 50;
                canvas.draw_text(145, y, left[i], 2, silk);
                canvas.draw_text(785, y, right[i], 2, silk);
            }
        }
        "arduino-nano" => {
            for i in 0..15 {
                let y = 148 + i * 50;
                canvas.draw_hline(150, 430, y, 4, trace_col);
                canvas.draw_hline(594, 874, y, 4, trace_col);
            }
            canvas.draw_text(370, 260, "ARDUINO", 3, silk);
            canvas.draw_text(415, 300, "NANO", 3, silk);
            canvas.draw_text(425, 680, "RST", 2, silk_dim);
            canvas.draw_text(360, 760, "TX RX PWR L", 2, silk_dim);
            let left = ["D13","3V3","REF","A0","A1","A2","A3","A4","A5","A6","A7","5V","RST","GND","VIN"];
            let right = ["D12","D11","D10","D9","D8","D7","D6","D5","D4","D3","D2","GND","RST","RX0","TX1"];
            for i in 0..15 {
                let y = 140 + (i as i32) * 50;
                canvas.draw_text(155, y, left[i], 2, silk);
                canvas.draw_text(780, y, right[i], 2, silk);
            }
        }
        "stm32-bluepill" => {
            for i in 0..15 {
                let y = 148 + i * 50;
                canvas.draw_hline(150, 430, y, 4, trace_col);
                canvas.draw_hline(594, 874, y, 4, trace_col);
            }
            canvas.draw_text(350, 270, "STM32F103C8", 2, silk);
            canvas.draw_text(385, 650, "BOOT0/1", 2, silk);
            let left = ["3V3","C13","C14","C15","PA0","PA1","PA2","PA3","PA4","PA5","PA6","PA7","GND","GND","5V"];
            let right = ["GND","B12","B13","B14","B15","PA8","PA9","A10","A11","A12","PB6","PB7","PB8","PB9","3V3"];
            for i in 0..15 {
                let y = 140 + (i as i32) * 50;
                canvas.draw_text(155, y, left[i], 2, silk);
                canvas.draw_text(780, y, right[i], 2, silk);
            }
        }
        "waveshare-rp2040-zero" => {
            for i in 0..11 {
                let y = 160 + i * 70;
                canvas.draw_hline(160, 440, y, 4, trace_col);
                canvas.draw_hline(584, 864, y, 4, trace_col);
            }
            canvas.draw_text(330, 290, "WAVESHARE", 3, silk);
            canvas.draw_text(320, 340, "RP2040-ZERO", 3, silk);
            canvas.draw_text(260, 520, "BOOT", 2, silk);
            canvas.draw_text(680, 520, "RESET", 2, silk);
            canvas.draw_text(440, 560, "RGB", 2, silk_dim);

            let left = ["5V", "GND", "3V3", "G29", "G28", "G27", "G26", "G15", "G14"];
            for (i, lbl) in left.iter().enumerate() {
                let y = 150 + (i as i32) * 76;
                canvas.draw_text(130, y, lbl, 2, silk);
            }
            let right = ["G0", "G1", "G2", "G3", "G4", "G5", "G6", "G7", "G8", "G9", "G10"];
            for (i, lbl) in right.iter().enumerate() {
                let y = 150 + (i as i32) * 76;
                canvas.draw_text(800, y, lbl, 2, silk);
            }
            // Bottom edge castellated pins
            canvas.draw_text(250, 920, "G14", 2, silk);
            canvas.draw_text(370, 920, "G13", 2, silk);
            canvas.draw_text(490, 920, "G12", 2, silk);
            canvas.draw_text(610, 920, "G11", 2, silk);
            canvas.draw_text(730, 920, "G10", 2, silk);
        }
        _ => {
            // ESP32 DevKit V1 (30-Pin)
            for i in 0..15 {
                let y = 152 + i * 49;
                canvas.draw_hline(125, 340, y, 4, trace_col);
                canvas.draw_hline(684, 900, y, 4, trace_col);
                canvas.draw_via(330, y, 5, gold);
                canvas.draw_via(694, y, 5, gold);
            }
            canvas.draw_rect_outline(210, 75, 604, 430, 2, silk_dim);
            canvas.draw_text(320, 525, "ESP32-DEVKIT-V1", 2, silk);
            canvas.draw_text(215, 880, "EN", 2, silk);
            canvas.draw_text(745, 880, "BOOT", 2, silk);
            canvas.draw_text(315, 845, "PWR", 2, silk_dim);
            canvas.draw_text(645, 845, "D2", 2, silk_dim);

            let left = ["3V3","VP","VN","D34","D35","D32","D33","D25","D26","D27","D14","D12","D13","GND","VIN"];
            let right = ["GND","D23","D22","TX0","RX0","D21","D19","D18","D5","TX2","RX2","D4","D0","D2","D15"];
            for i in 0..15 {
                let y = 144 + (i as i32) * 49;
                canvas.draw_text(132, y, left[i], 2, silk);
                canvas.draw_text(808, y, right[i], 2, silk);
            }
        }
    }

    TextureData {
        width: w,
        height: h,
        rgba: canvas.rgba,
    }
}

struct PcbCanvas {
    w: i32,
    h: i32,
    rgba: Vec<u8>,
}

impl PcbCanvas {
    fn new(w: u32, h: u32, bg: [u8; 3]) -> Self {
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let grain = if ((x / 3) + (y / 3)).is_multiple_of(2) { 2i16 } else { -1i16 };
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx] = (bg[0] as i16 + grain).clamp(0, 255) as u8;
                rgba[idx + 1] = (bg[1] as i16 + grain).clamp(0, 255) as u8;
                rgba[idx + 2] = (bg[2] as i16 + grain).clamp(0, 255) as u8;
                rgba[idx + 3] = 255;
            }
        }
        Self { w: w as i32, h: h as i32, rgba }
    }

    fn set_px(&mut self, x: i32, y: i32, col: [u8; 4]) {
        if x >= 0 && x < self.w && y >= 0 && y < self.h {
            let idx = ((y * self.w + x) * 4) as usize;
            self.rgba[idx] = col[0];
            self.rgba[idx + 1] = col[1];
            self.rgba[idx + 2] = col[2];
            self.rgba[idx + 3] = col[3];
        }
    }

    fn fill_rect(&mut self, x0: i32, y0: i32, rw: i32, rh: i32, col: [u8; 4]) {
        for y in y0..(y0 + rh) {
            for x in x0..(x0 + rw) {
                self.set_px(x, y, col);
            }
        }
    }

    fn draw_rect_outline(&mut self, x0: i32, y0: i32, rw: i32, rh: i32, thick: i32, col: [u8; 4]) {
        self.fill_rect(x0, y0, rw, thick, col);
        self.fill_rect(x0, y0 + rh - thick, rw, thick, col);
        self.fill_rect(x0, y0, thick, rh, col);
        self.fill_rect(x0 + rw - thick, y0, thick, rh, col);
    }

    fn draw_hline(&mut self, x0: i32, x1: i32, y: i32, thick: i32, col: [u8; 4]) {
        let xa = x0.min(x1);
        let xb = x0.max(x1);
        self.fill_rect(xa, y - thick / 2, xb - xa, thick, col);
    }

    fn draw_via(&mut self, cx: i32, cy: i32, r: i32, col: [u8; 4]) {
        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 <= r * r {
                    if d2 <= (r / 2) * (r / 2) {
                        self.set_px(cx + dx, cy + dy, [10, 12, 14, 255]);
                    } else {
                        self.set_px(cx + dx, cy + dy, col);
                    }
                }
            }
        }
    }

    fn draw_text(&mut self, mut x: i32, y: i32, text: &str, scale: i32, col: [u8; 4]) {
        for ch in text.chars() {
            let rows = glyph_5x7(ch.to_ascii_uppercase());
            for (ry, bits) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if (bits >> (4 - rx)) & 1 == 1 {
                        self.fill_rect(x + rx * scale, y + (ry as i32) * scale, scale, scale, col);
                    }
                }
            }
            x += 6 * scale;
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '~' => [0b00000, 0b00000, 0b01001, 0b10101, 0b10010, 0b00000, 0b00000],
        _ => [0; 7],
    }
}
