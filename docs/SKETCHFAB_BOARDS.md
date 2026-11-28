# Free 3D Microcontroller Board Catalog (Sketchfab / GrabCAD / KiCad)

T-PCB loads any standard glTF 2.0 Binary (`.glb`) board model declaratively with full multi-material PBR and embedded PNG silkscreen textures — no Rust recompile required.

## Adding a Board in 30 Seconds

1. Create a folder under `assets/boards/<board-id>/`
2. Place the downloaded `.glb` inside (e.g. `model.glb`)
3. Add a `board.json` pointing `"model": "model.glb"` with the board's pin definitions and anchor coordinates (`2.54 mm = 0.00254 m`).

## Recommended 20 Microcontroller Boards (Free CAD / Sketchfab / Official STEP -> GLB)

| # | Board | Recommended Folder ID | Nominal Size (mm) | Best Free 1:1 3D Sources |
|---|---|---|---|---|
| 1 | Arduino Uno R3 | `arduino-uno` | 53.3 x 68.6 | Sketchfab / Official Arduino STEP *(already integrated)* |
| 2 | ESP32 DevKit V1 (30-Pin) | `esp32-devkit-v1` | 28.0 x 52.0 | Sketchfab / GrabCAD (`DOIT ESP32 DEVKIT V1`) |
| 3 | ESP32-S3-DevKitC-1 | `esp32-s3-devkitc` | 25.4 x 62.7 | Espressif Official / GrabCAD STEP -> Blender `.glb` |
| 4 | ESP32-C3 SuperMini | `esp32-c3-supermini` | 18.0 x 22.5 | Sketchfab / GrabCAD (`ESP32-C3 SuperMini`) |
| 5 | Arduino Nano (ATmega328P) | `arduino-nano` | 18.0 x 45.0 | Official Arduino STEP / Sketchfab |
| 6 | Arduino Mega 2560 R3 | `arduino-mega-2560` | 53.3 x 101.5 | Official Arduino STEP / Sketchfab |
| 7 | Arduino Micro / Pro Micro | `arduino-pro-micro` | 18.0 x 33.0 | GrabCAD (`SparkFun Pro Micro`) |
| 8 | Raspberry Pi Pico / Pico W | `rp2040-pico` | 21.0 x 51.0 | Official Raspberry Pi STEP / Sketchfab |
| 9 | Raspberry Pi Zero 2 W | `rpi-zero-2w` | 30.0 x 65.0 | GrabCAD / Sketchfab |
| 10 | STM32F103C8T6 Blue Pill | `stm32-bluepill` | 22.8 x 53.3 | GrabCAD / Sketchfab (`STM32 Blue Pill`) |
| 11 | STM32F411 Black Pill | `stm32-blackpill` | 20.8 x 52.8 | WeAct GitHub STEP / GrabCAD |
| 12 | STM32 Nucleo-64 (F446RE) | `stm32-nucleo-64` | 70.0 x 82.5 | Official STMicroelectronics CAD STEP |
| 13 | Teensy 4.0 | `teensy-4-0` | 17.8 x 35.6 | PJRC / GrabCAD STEP |
| 14 | Teensy 4.1 | `teensy-4-1` | 17.8 x 61.0 | PJRC / GrabCAD STEP |
| 15 | NodeMCU ESP8266 (Amica) | `nodemcu-esp8266` | 25.4 x 48.3 | Sketchfab / GrabCAD |
| 16 | Wemos D1 Mini (ESP8266) | `wemos-d1-mini` | 25.6 x 34.2 | Sketchfab / GrabCAD |
| 17 | Seeed Studio XIAO RP2040 | `xiao-rp2040` | 17.5 x 21.0 | Official Seeed Studio STEP |
| 18 | Adafruit Feather ESP32-S3 | `feather-esp32-s3` | 22.9 x 50.8 | Adafruit CAD GitHub (`Adafruit_CAD_Parts`) |
| 19 | ATtiny85 Digispark USB | `digispark-attiny85` | 17.5 x 27.0 | GrabCAD / Sketchfab |
| 20 | BBC micro:bit V2 | `bbc-microbit-v2` | 42.0 x 52.0 | GrabCAD / Sketchfab |

## Converting STEP to GLB (if downloading from GrabCAD / Official Docs)

1. Open the `.step` file in **FreeCAD** or **KiCad 3D Viewer** -> Export as `.glb` / `.gltf` (or `.obj` -> Blender -> Export glTF 2.0 `.glb` with `+Y Up`).
2. Drop the `.glb` into `assets/boards/<board-id>/`. T-PCB automatically caches it in static VRAM buffers with full multi-material textures.
