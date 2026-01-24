/**
 * Alloy Binary Protocol
 *
 * Two-way communication between JavaScript and Rust using binary encoding:
 * - CommandBuffer (JS -> Rust): UI operations that modify the ShadowDOM
 * - EventBuffer (Rust -> JS): User input events delivered to event handlers
 *
 * Binary format reduces communication overhead by ~75% compared to JSON.
 */

// ============================================================================
// Command Buffer (JS -> Rust)
// ============================================================================

export const enum CommandOp {
  CREATE_NODE = 1, // [tag: string]
  SET_TEXT = 2, // [text: string]
  SET_STYLE = 3, // [key: string, value: string]
  APPEND_CHILD = 4, // [child_id: u32]
  SET_ROOT = 5, // (no data)
  ADD_LISTENER = 6, // [event: string]
}

export interface CommandWriter {
  writeU8(value: number): void;
  writeU32(value: number): void;
  writeString(value: string): void;
  flush(): Uint8Array;
  reset(): void;
}

/**
 * Encodes UI commands into binary format for Rust consumption.
 * Uses dynamic buffer expansion for efficient memory management.
 */
export class BinaryCommandWriter implements CommandWriter {
  private buffer: Uint8Array;
  private view: DataView;
  private cursor: number = 0;
  private stringEncoder = new TextEncoder();

  constructor(capacity: number = 4096) {
    this.buffer = new Uint8Array(capacity);
    this.view = new DataView(this.buffer.buffer);
  }

  writeU8(value: number): void {
    if (this.cursor + 1 > this.buffer.length) this.expand();
    this.view.setUint8(this.cursor, value);
    this.cursor += 1;
  }

  writeU32(value: number): void {
    if (this.cursor + 4 > this.buffer.length) this.expand();
    // Little-endian byte order for compatibility
    this.view.setUint32(this.cursor, value, true);
    this.cursor += 4;
  }

  writeString(value: string): void {
    const encoded = this.stringEncoder.encode(value);
    const len = encoded.length;

    // Write length as u32 first
    if (this.cursor + 4 > this.buffer.length) this.expand();
    this.view.setUint32(this.cursor, len, true);
    this.cursor += 4;

    // Write string bytes
    if (this.cursor + len > this.buffer.length) this.expand();
    this.buffer.set(encoded, this.cursor);
    this.cursor += len;
  }

  flush(): Uint8Array {
    return this.buffer.slice(0, this.cursor);
  }

  reset(): void {
    this.cursor = 0;
  }

  private expand(): void {
    const newCapacity = this.buffer.length * 2;
    const newBuffer = new Uint8Array(newCapacity);
    newBuffer.set(this.buffer);
    this.buffer = newBuffer;
    this.view = new DataView(this.buffer.buffer);
  }
}

/**
 * Writes a command to create a new DOM node
 */
export function writeCreateNode(writer: CommandWriter, nodeId: number, tag: string): void {
  writer.writeU8(CommandOp.CREATE_NODE);
  writer.writeU32(nodeId);
  writer.writeString(tag);
}

/// Set text content for a node
export function writeSetText(writer: CommandWriter, nodeId: number, text: string): void {
  writer.writeU8(CommandOp.SET_TEXT);
  writer.writeU32(nodeId);
  writer.writeString(text);
}

/// Apply CSS style property to a node
export function writeSetStyle(
  writer: CommandWriter,
  nodeId: number,
  key: string,
  value: string,
): void {
  writer.writeU8(CommandOp.SET_STYLE);
  writer.writeU32(nodeId);
  writer.writeString(key);
  writer.writeString(value);
}

/// Add child node to parent
export function writeAppendChild(writer: CommandWriter, parentId: number, childId: number): void {
  writer.writeU8(CommandOp.APPEND_CHILD);
  writer.writeU32(parentId);
  writer.writeU32(childId);
}

/// Set the root node of the UI tree
export function writeSetRoot(writer: CommandWriter, nodeId: number): void {
  writer.writeU8(CommandOp.SET_ROOT);
  writer.writeU32(nodeId);
}

/// Register event listener on a node
export function writeAddListener(writer: CommandWriter, nodeId: number, event: string): void {
  writer.writeU8(CommandOp.ADD_LISTENER);
  writer.writeU32(nodeId);
  writer.writeString(event);
}

// ============================================================================
// Event Buffer (Rust -> JS)
// ============================================================================

export const enum EventType {
  MOUSE_MOVE = 1,
  MOUSE_DOWN = 2,
  MOUSE_UP = 3,
  CLICK = 4,
  KEY_DOWN = 5,
  KEY_UP = 6,
  WINDOW_RESIZE = 7,
}

export interface Event {
  type: EventType;
  targetId: number;
  data?: Record<string, any>;
}

/**
 * Decodes binary event buffer from Rust
 */
export class BinaryEventReader {
  private view: DataView;
  private cursor: number = 0;
  private stringDecoder = new TextDecoder();

  constructor(buffer: ArrayBuffer) {
    this.view = new DataView(buffer);
  }

  readU8(): number {
    const value = this.view.getUint8(this.cursor);
    this.cursor += 1;
    return value;
  }

  readU32(): number {
    const value = this.view.getUint32(this.cursor, true);
    this.cursor += 4;
    return value;
  }

  readString(): string {
    const len = this.readU32();
    const bytes = new Uint8Array(this.view.buffer, this.cursor, len);
    this.cursor += len;
    return this.stringDecoder.decode(bytes);
  }

  readEvent(): Event | null {
    if (this.cursor >= this.view.byteLength) return null;

    const type = this.readU8() as EventType;
    const targetId = this.readU32();

    const event: Event = { type, targetId, data: {} };

    // Parse event-specific data
    switch (type) {
      case EventType.MOUSE_MOVE:
        event.data!.x = this.readU32();
        event.data!.y = this.readU32();
        break;
      case EventType.CLICK:
        event.data!.x = this.readU32();
        event.data!.y = this.readU32();
        break;
      case EventType.KEY_DOWN:
      case EventType.KEY_UP:
        event.data!.key = this.readString();
        break;
      case EventType.WINDOW_RESIZE:
        event.data!.width = this.readU32();
        event.data!.height = this.readU32();
        break;
    }

    return event;
  }

  readAll(): Event[] {
    const events: Event[] = [];
    let event;
    while ((event = this.readEvent()) !== null) {
      events.push(event);
    }
    return events;
  }
}
