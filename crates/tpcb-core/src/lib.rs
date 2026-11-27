pub mod board;
pub mod component;
pub mod error;
pub mod glb_gen;
pub mod history;
pub mod project;
pub mod registry;

pub use board::{Anchor, BoardDef, BoardPin, BusDef, PinKind, PowerSpec};
pub use component::{ComponentCategory, ComponentDef, ComponentPin, PinRole, SimSpec, SimType};
pub use error::{Result, TpcbError};
pub use history::UndoStack;
pub use project::{
    CodeFile, CodeLanguage, DEFAULT_BLINK_CODE, PinAnalysis, PinUsageStatus, PlacedComponent,
    Project, ProjectManifest, SceneState, Wire, WireEndpoint, analyze_pins,
};
pub use registry::{AssetRegistry, ensure_default_assets};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_tpcb_roundtrip() {
        let proj = Project::starter_blink();
        let bytes = proj.save_to_bytes().expect("save .tpcb bytes");
        assert!(bytes.len() > 64);

        let loaded = Project::load_from_bytes(&bytes).expect("load .tpcb bytes");
        assert_eq!(loaded.manifest.name, proj.manifest.name);
        assert_eq!(loaded.scene.board_id, "esp32-devkit-v1");
        assert_eq!(loaded.scene.components.len(), 1);
        assert_eq!(loaded.scene.wires.len(), 2);
        assert!(loaded.code.source.contains("digitalWrite"));
    }

    #[test]
    fn test_glb_builder_magic_header() {
        let glb = glb_gen::build_esp32_glb();
        assert_eq!(&glb[0..4], b"glTF");
        let version = u32::from_le_bytes(glb[4..8].try_into().unwrap());
        let length = u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize;
        assert_eq!(version, 2);
        assert_eq!(length, glb.len());
    }

    #[test]
    fn test_undo_redo_stack() {
        let mut stack = UndoStack::new(8);
        let mut s = SceneState::default();
        stack.push(s.clone());
        s.add_component("led-red", "LED", [0.0, 0.0, 0.0]);
        assert!(stack.can_undo());

        let restored = stack.undo(&s).expect("undo");
        assert!(restored.components.is_empty());
        assert!(stack.can_redo());

        let redone = stack.redo(&restored).expect("redo");
        assert_eq!(redone.components.len(), 1);
    }
}
