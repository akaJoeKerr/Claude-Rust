//! Terminal input handling for TUI

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use std::sync::mpsc::{self, Sender};
use std::thread;

/// TUI input event
#[derive(Debug, Clone)]
pub enum TuiInputEvent {
    Key(char),
    Ctrl(char),
    Enter,
    Backspace,
    Esc,
    Quit,
    Unknown,
}

/// Input handler that listens to keyboard events
pub struct InputHandler {
    event_sender: Sender<TuiInputEvent>,
}

impl InputHandler {
    /// Start listening to keyboard events
    pub fn start(event_sender: Sender<TuiInputEvent>) -> std::io::Result<Self> {
        let event_sender_clone = event_sender.clone();
        let handler = Self { event_sender };

        // Spawn input listener thread
        thread::spawn(move || {
            loop {
                if let Event::Key(key) = event::read().unwrap() {
                    if key.kind == KeyEventKind::Press {
                        let event = match key.code {
                            KeyCode::Char(c) => {
                                // Check for Ctrl key combinations
                                if key.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) {
                                    TuiInputEvent::Ctrl(c.to_ascii_lowercase())
                                } else {
                                    TuiInputEvent::Key(c)
                                }
                            }
                            KeyCode::Enter => TuiInputEvent::Enter,
                            KeyCode::Backspace => TuiInputEvent::Backspace,
                            KeyCode::Esc => TuiInputEvent::Esc,
                            KeyCode::Char('q') => TuiInputEvent::Quit,
                            KeyCode::Char('c') if key.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => TuiInputEvent::Quit,
                            _ => TuiInputEvent::Unknown,
                        };

                        // Send event
                        let _ = event_sender_clone.send(event);
                    }
                }
            }
        });

        Ok(handler)
    }
}

/// Convert TuiInputEvent to PermissionManager key
pub fn to_permission_key(event: &TuiInputEvent) -> Option<char> {
    match event {
        TuiInputEvent::Key(c) => Some(*c),
        TuiInputEvent::Ctrl(c) => Some(*c),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_conversion() {
        let key_event = TuiInputEvent::Key('y');
        assert_eq!(to_permission_key(&key_event), Some('y'));

        let ctrl_event = TuiInputEvent::Ctrl('n');
        assert_eq!(to_permission_key(&ctrl_event), Some('n'));

        let enter_event = TuiInputEvent::Enter;
        assert_eq!(to_permission_key(&enter_event), None);
    }
}
