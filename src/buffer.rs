//! Binary Command Buffer Parser for Alloy Runtime
//!
//! This module provides utilities for parsing binary commands sent from JavaScript
//! back to the Rust runtime. Commands follow the format:
//! `[OpCode(1B)][NodeID(4B)][Payload...]`
//!
//! This binary protocol reduces communication overhead by ~75% compared to JSON.

use std::io::{Cursor, Read};

/// Commands sent from JavaScript to control the UI
///
/// Each command modifies the ShadowDOM node tree managed by the Rust backend.
#[derive(Debug, Clone)]
pub enum BinaryCommand {
    /// Create a new DOM node with given tag
    CreateNode { node_id: u32, tag: String },
    /// Set text content of a node
    SetText { node_id: u32, text: String },
    /// Apply CSS style to a node
    SetStyle {
        node_id: u32,
        key: String,
        value: String,
    },
    /// Append child to parent node
    AppendChild { parent_id: u32, child_id: u32 },
    /// Set root node of the UI tree
    SetRoot { node_id: u32 },
    /// Register event listener on node
    AddListener { node_id: u32, event: String },
}

/// Reads and parses binary command buffer from JavaScript
pub struct BinaryCommandReader {
    cursor: Cursor<Vec<u8>>,
}

impl BinaryCommandReader {
    /// Create a new reader from a byte buffer
    pub fn new(buffer: &[u8]) -> Self {
        Self {
            cursor: Cursor::new(buffer.to_vec()),
        }
    }

    fn read_u8(&mut self) -> std::io::Result<u8> {
        let mut buf = [0u8; 1];
        self.cursor.read_exact(&mut buf)?;
        Ok(buf[0])
    }

    fn read_u32(&mut self) -> std::io::Result<u32> {
        let mut buf = [0u8; 4];
        self.cursor.read_exact(&mut buf)?;
        Ok(u32::from_le_bytes(buf))
    }

    fn read_string(&mut self) -> std::io::Result<String> {
        let len = self.read_u32()? as usize;
        let mut buf = vec![0u8; len];
        self.cursor.read_exact(&mut buf)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    /// Read next command from buffer, returns None on EOF
    pub fn read_command(&mut self) -> Option<BinaryCommand> {
        if self.cursor.position() as usize >= self.cursor.get_ref().len() {
            return None;
        }

        match self.read_u8() {
            Ok(opcode) => {
                match opcode {
                    1 => {
                        // CREATE_NODE
                        let node_id = self.read_u32().ok()?;
                        let tag = self.read_string().ok()?;
                        eprintln!(
                            "[BUFFER DEBUG] Parsed CREATE_NODE opcode: node_id={}, tag={}",
                            node_id, tag
                        );
                        Some(BinaryCommand::CreateNode { node_id, tag })
                    }
                    2 => {
                        // SET_TEXT
                        let node_id = self.read_u32().ok()?;
                        let text = self.read_string().ok()?;
                        eprintln!(
                            "[BUFFER DEBUG] Parsed SET_TEXT opcode: node_id={}, text='{}'",
                            node_id, text
                        );
                        Some(BinaryCommand::SetText { node_id, text })
                    }
                    3 => {
                        // SET_STYLE
                        let node_id = self.read_u32().ok()?;
                        let key = self.read_string().ok()?;
                        let value = self.read_string().ok()?;
                        eprintln!(
                            "[BUFFER DEBUG] Parsed SET_STYLE opcode: node_id={}, key='{}', value='{}'",
                            node_id, key, value
                        );
                        Some(BinaryCommand::SetStyle {
                            node_id,
                            key,
                            value,
                        })
                    }
                    4 => {
                        // APPEND_CHILD
                        let parent_id = self.read_u32().ok()?;
                        let child_id = self.read_u32().ok()?;
                        eprintln!(
                            "[BUFFER DEBUG] Parsed APPEND_CHILD opcode: parent_id={}, child_id={}",
                            parent_id, child_id
                        );
                        Some(BinaryCommand::AppendChild {
                            parent_id,
                            child_id,
                        })
                    }
                    5 => {
                        // SET_ROOT
                        let node_id = self.read_u32().ok()?;
                        eprintln!("[BUFFER DEBUG] Parsed SET_ROOT opcode: node_id={}", node_id);
                        Some(BinaryCommand::SetRoot { node_id })
                    }
                    6 => {
                        // ADD_LISTENER
                        let node_id = self.read_u32().ok()?;
                        let event = self.read_string().ok()?;
                        eprintln!(
                            "[BUFFER DEBUG] Parsed ADD_LISTENER opcode: node_id={}, event='{}'",
                            node_id, event
                        );
                        Some(BinaryCommand::AddListener { node_id, event })
                    }
                    _ => {
                        eprintln!("[BUFFER DEBUG] Unknown opcode: {}", opcode);
                        None
                    }
                }
            }
            Err(e) => {
                eprintln!("[BUFFER DEBUG] Error reading opcode: {}", e);
                None
            }
        }
    }

    /// Read all remaining commands from buffer
    pub fn read_all(&mut self) -> Vec<BinaryCommand> {
        let mut commands = Vec::new();
        while let Some(cmd) = self.read_command() {
            commands.push(cmd);
        }
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_create_node() {
        // [1, 0x00000001, len=3, "div"]
        let mut buffer = vec![1u8];
        buffer.extend_from_slice(&(1u32).to_le_bytes());
        buffer.extend_from_slice(&(3u32).to_le_bytes());
        buffer.extend_from_slice(b"div");

        let mut reader = BinaryCommandReader::new(&buffer);
        match reader.read_command() {
            Some(BinaryCommand::CreateNode { node_id, tag }) => {
                assert_eq!(node_id, 1);
                assert_eq!(tag, "div");
            }
            other => panic!("Unexpected: {:?}", other),
        }
    }

    #[test]
    fn test_parse_set_text() {
        let mut buffer = vec![2u8];
        buffer.extend_from_slice(&(1u32).to_le_bytes());
        buffer.extend_from_slice(&(5u32).to_le_bytes());
        buffer.extend_from_slice(b"Count");

        let mut reader = BinaryCommandReader::new(&buffer);
        match reader.read_command() {
            Some(BinaryCommand::SetText { node_id, text }) => {
                assert_eq!(node_id, 1);
                assert_eq!(text, "Count");
            }
            other => panic!("Unexpected: {:?}", other),
        }
    }
}
