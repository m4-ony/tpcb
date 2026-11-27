#[derive(Debug, Clone)]
pub struct UndoStack<T: Clone + PartialEq> {
    undo_buf: Vec<T>,
    redo_buf: Vec<T>,
    max_entries: usize,
}

impl<T: Clone + PartialEq> Default for UndoStack<T> {
    fn default() -> Self {
        Self::new(64)
    }
}

impl<T: Clone + PartialEq> UndoStack<T> {
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo_buf: Vec::new(),
            redo_buf: Vec::new(),
            max_entries: max_entries.max(4),
        }
    }

    pub fn push(&mut self, state: T) {
        if self.undo_buf.last() == Some(&state) {
            return;
        }
        if self.undo_buf.len() >= self.max_entries {
            self.undo_buf.remove(0);
        }
        self.undo_buf.push(state);
        self.redo_buf.clear();
    }

    pub fn undo(&mut self, current: &T) -> Option<T> {
        let prev = self.undo_buf.pop()?;
        self.redo_buf.push(current.clone());
        Some(prev)
    }

    pub fn redo(&mut self, current: &T) -> Option<T> {
        let next = self.redo_buf.pop()?;
        self.undo_buf.push(current.clone());
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_buf.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_buf.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo_buf.clear();
        self.redo_buf.clear();
    }
}
