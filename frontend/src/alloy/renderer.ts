/**
 * Alloy Custom Renderer - SolidJS Universal
 *
 * Implements a minimal SolidJS/universal custom renderer that translates
 * render operations into Alloy binary commands for Rust consumption.
 *
 * This follows the standard SolidJS Universal renderer pattern, allowing
 * SolidJS to be used with a custom DOM-like implementation.
 */

import { createRenderer } from "solid-js/universal";
import {
  BinaryCommandWriter,
  writeCreateNode,
  writeSetText,
  writeSetStyle,
  writeAppendChild,
  writeSetRoot,
  writeAddListener,
} from "./buffer.js";

// ============================================================================
// Global State
// ============================================================================

let nodeCounter = 0;
let commandWriter: BinaryCommandWriter;
let eventListeners: Map<GenNode, Map<string, Function>> = new Map();
let eventRegistry: Map<number, Map<string, Function>> = new Map(); // nodeId -> eventType -> handler

// ============================================================================
// Node Implementation
// ============================================================================

/// DOM-like node representation that generates binary commands
export class GenNode {
  id: number;
  tag: string;
  children: GenNode[] = [];
  parent: GenNode | null = null;
  _text: string = "";
  styles: Record<string, string> = {};
  attributes: Record<string, string> = {};

  constructor(tag: string) {
    this.id = nodeCounter++;
    this.tag = tag;
    // Send CREATE_NODE command to Rust
    writeCreateNode(commandWriter, this.id, tag);
  }

  appendChild(child: GenNode | string): void {
    if (typeof child === "string") {
      this._text = child;
      writeSetText(commandWriter, this.id, child);
    } else {
      this.children.push(child);
      child.parent = this;
      writeAppendChild(commandWriter, this.id, child.id);
    }
  }

  insertBefore(newChild: GenNode | string, refChild: GenNode | null | undefined): void {
    if (typeof newChild === "string") {
      this._text = newChild;
      writeSetText(commandWriter, this.id, newChild);
    } else {
      if (refChild === null || refChild === undefined) {
        this.appendChild(newChild);
      } else {
        const index = this.children.indexOf(refChild);
        if (index >= 0) {
          this.children.splice(index, 0, newChild);
          newChild.parent = this;
          writeAppendChild(commandWriter, this.id, newChild.id);
        }
      }
    }
  }

  removeChild(child: GenNode): void {
    const index = this.children.indexOf(child);
    if (index >= 0) {
      this.children.splice(index, 1);
      child.parent = null;
    }
  }

  /// Register event listener and send to Rust
  addEventListener(event: string, handler: EventListener): void {
    if (!eventListeners.has(this)) {
      eventListeners.set(this, new Map());
    }
    const handlers = eventListeners.get(this)!;
    handlers.set(event, handler as Function);

    // Also register in eventRegistry for Rust to access
    if (!eventRegistry.has(this.id)) {
      eventRegistry.set(this.id, new Map());
    }
    eventRegistry.get(this.id)!.set(event, handler as Function);

    writeAddListener(commandWriter, this.id, event);
  }

  removeEventListener(event: string): void {
    const handlers = eventListeners.get(this);
    if (handlers) {
      handlers.delete(event);
    }
  }

  get textContent(): string {
    return this._text;
  }

  set textContent(value: string) {
    this._text = value;
    writeSetText(commandWriter, this.id, value);
  }
}

// ============================================================================
// SolidJS Universal Renderer Implementation
// ============================================================================

/// Standard SolidJS renderer interface - translates virtual DOM to GenNode
export const {
  render,
  effect,
  memo,
  createComponent,
  createElement,
  createTextNode,
  insertNode,
  insert,
  spread,
  setProp,
  mergeProps,
  use,
} = createRenderer({
  createElement(tag: string): GenNode {
    return new GenNode(tag);
  },

  createTextNode(text: string): GenNode {
    const node = new GenNode("text");
    node.textContent = text;
    return node;
  },

  replaceText(node: GenNode, text: string): void {
    node.textContent = text;
  },

  /// Set properties on nodes (attributes, styles, event listeners)
  setProperty(node: GenNode, name: string, value: any): void {
    if (name === "textContent" || name === "innerText") {
      node.textContent = String(value ?? "");
    } else if (name === "innerHTML") {
      if (typeof (globalThis as any).print === "function") {
        (globalThis as any).print("[WARN] innerHTML is not supported in Alloy");
      }
    } else if (name === "style") {
      // Handle style objects
      if (typeof value === "string") {
        const declarations = value.split(";");
        declarations.forEach((decl) => {
          const [key, val] = decl.split(":").map((s) => s.trim());
          if (key && val) {
            writeSetStyle(commandWriter, node.id, key, val);
            node.styles[key] = val;
          }
        });
      } else if (typeof value === "object" && value !== null) {
        // Style object - convert to Rust commands
        Object.entries(value).forEach(([k, v]) => {
          if (v !== null && v !== undefined) {
            const strVal = String(v);
            writeSetStyle(commandWriter, node.id, k, strVal);
            node.styles[k] = strVal;
          }
        });
      }
    } else if (name === "class" || name === "className") {
      node.attributes["class"] = String(value ?? "");
    } else if (name.startsWith("on")) {
      // Event listener
      const eventName = name.slice(2).toLowerCase();
      if (typeof value === "function") {
        node.addEventListener(eventName, value);
      }
    } else {
      // Other attributes
      node.attributes[name] = String(value ?? "");
      writeSetStyle(commandWriter, node.id, name, String(value ?? ""));
    }
  },

  insertNode(parent: GenNode, node: GenNode | string, anchor: GenNode | null): void {
    if (typeof node === "string") {
      parent.appendChild(node);
    } else {
      parent.insertBefore(node, anchor);
    }
  },

  isTextNode(node: any): boolean {
    return node instanceof GenNode && node.tag === "text";
  },

  removeNode(parent: GenNode, node: GenNode): void {
    parent.removeChild(node);
  },

  getParentNode(node: GenNode): GenNode | null {
    return node.parent;
  },

  getFirstChild(node: GenNode): GenNode | null {
    return node.children[0] ?? null;
  },

  getNextSibling(node: GenNode): GenNode | null {
    const parent = node.parent;
    if (!parent) return null;
    const index = parent.children.indexOf(node);
    return parent.children[index + 1] ?? null;
  },
});

// ============================================================================
// Alloy Initialization and Utilities
// ============================================================================

/// Initialize renderer with a command writer
export function initRenderer(writer: BinaryCommandWriter): void {
  commandWriter = writer;
  nodeCounter = 0;
  eventListeners.clear();
}

/// Send accumulated commands to Rust backend
export async function flushCommands(): Promise<void> {
  const buffer = commandWriter.flush();
  if (buffer.length > 0) {
    if (typeof (globalThis as any).__alloy_flush === "function") {
      await (globalThis as any).__alloy_flush(buffer);
    }
    commandWriter.reset();
  }
}

/// Set root node - must be called before rendering
export function setRoot(node: GenNode): void {
  writeSetRoot(commandWriter, node.id);
}

// ============================================================================
// Event Dispatch Handler
// ============================================================================

/// Dispatch events from Rust to JavaScript handlers
export function handleEvent(nodeId: number, eventType: string): void {
  const handlers = eventRegistry.get(nodeId);

  if (!handlers) {
    if (typeof (globalThis as any).print === "function") {
      (globalThis as any).print(`[Event] No handlers for node ${nodeId}`);
    }
    return;
  }

  const handler = handlers.get(eventType);
  if (!handler) {
    if (typeof (globalThis as any).print === "function") {
      (globalThis as any).print(`[Event] No handler for ${eventType} on node ${nodeId}`);
    }
    return;
  }

  try {
    // Create synthetic event object
    const event = {
      type: eventType,
      target: { id: nodeId },
    };
    handler(event);
  } catch (err: any) {
    if (typeof (globalThis as any).print === "function") {
      (globalThis as any).print(`[ERROR] Event handler failed: ${err?.message || String(err)}`);
    }
  }
}

// Expose event handler to Rust
if (typeof globalThis !== "undefined") {
  (globalThis as any).__alloy_handle_event = handleEvent;
}

// ============================================================================
// Forward SolidJS Control Flow (standard SolidJS)
// ============================================================================

export {
  For,
  Show,
  Suspense,
  SuspenseList,
  Switch,
  Match,
  Index,
  ErrorBoundary,
  createSignal,
  createEffect,
  createMemo,
  batch,
  untrack,
} from "solid-js";
