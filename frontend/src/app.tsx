/**
 * Alloy Counter Application
 *
 * Standard SolidJS application demonstrating the Alloy custom renderer.
 * This application creates reactive UI that gets translated to binary commands
 * sent to the Rust backend for rendering via GPUI.
 */

import { createSignal, Show } from "solid-js";
import { BinaryCommandWriter } from "./alloy/buffer.js";
import { initRenderer, render, setRoot, flushCommands, GenNode } from "./alloy/renderer.js";

declare function print(msg: string): void;

function Counter() {
  const [count, setCount] = createSignal(0);

  return (
    <div
      style={{
        display: "flex",
        "flex-direction": "column",
        "align-items": "center",
        "justify-content": "center",
        width: "100%",
        height: "100%",
        padding: "20px",
        "font-family": "system-ui, -apple-system, sans-serif",
      }}
    >
      <div
        style={{
          "font-size": "24px",
          "font-weight": "bold",
          "margin-bottom": "20px",
        }}
      >
        Alloy Counter
      </div>

      <div
        style={{
          "font-size": "3em",
          "font-weight": "bold",
          color: "#007bff",
          "margin-bottom": "20px",
          "min-width": "100px",
          "text-align": "center",
        }}
      >
        Count: {count()}
      </div>

      <div
        style={{
          display: "flex",
          gap: "10px",
          "flex-wrap": "wrap",
          "justify-content": "center",
        }}
      >
        <button
          onClick={() => setCount((c) => c - 1)}
          style={{
            padding: "10px 20px",
            "font-size": "1em",
            "background-color": "#dc3545",
            color: "white",
            border: "none",
            "border-radius": "4px",
            cursor: "pointer",
            "font-weight": "bold",
          }}
        >
          - Decrement
        </button>

        <button
          onClick={() => setCount((c) => c + 1)}
          style={{
            padding: "10px 20px",
            "font-size": "1em",
            "background-color": "#28a745",
            color: "white",
            border: "none",
            "border-radius": "4px",
            cursor: "pointer",
            "font-weight": "bold",
          }}
        >
          + Increment
        </button>

        <button
          onClick={() => setCount(0)}
          style={{
            padding: "10px 20px",
            "font-size": "1em",
            "background-color": "#6c757d",
            color: "white",
            border: "none",
            "border-radius": "4px",
            cursor: "pointer",
            "font-weight": "bold",
          }}
        >
          ⟲ Reset
        </button>
      </div>

      <div
        style={{
          "margin-top": "30px",
          padding: "10px 20px",
          "background-color": "#e2e3e5",
          "border-radius": "4px",
          "font-size": "0.9em",
          color: "#333",
          "min-width": "200px",
          "text-align": "center",
        }}
      >
        <Show
          when={count() === 0}
          fallback={
            count() > 0
              ? `Positive: ${count()}`
              : `Negative: ${count()}`
          }
        >
          Count is zero
        </Show>
      </div>
    </div>
  );
}

// ============================================================================
// Application Entry Point and Initialization
// ============================================================================

async function main() {
  try {
    // Initialize the binary command writer and renderer
    const writer = new BinaryCommandWriter();
    initRenderer(writer);

    // Render the app into the root node
    const rootNode = new GenNode("div");
    render(() => <Counter />, rootNode);
    setRoot(rootNode);

    // Send all accumulated commands to Rust
    await flushCommands();
    print("Alloy app initialized!");
  } catch (err: any) {
    print("ERROR: " + (err?.message || String(err)));
  }
}

// Expose functions to global scope for Rust to call
if (typeof globalThis !== "undefined") {
  (globalThis as any).__alloy_init_app = main;
  (globalThis as any).__alloy_flush_commands = flushCommands;
}

print("Alloy app module loaded.");

// Auto-initialize on module load
main().catch(print);
