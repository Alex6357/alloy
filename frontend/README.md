# Alloy Frontend Adapter

This package acts as the bridge between **SolidJS** and the **Alloy Rust Engine**.

It implements a [SolidJS Custom Renderer](https://www.solidjs.com/docs/latest/api#createrenderer) that intercepts DOM operations and translates them into a highly optimized **Binary Command Stream**.

## ⚡️ How it works

To the developer, it looks like standard SolidJS. To the engine, it looks like a stream of bytecodes.

### 1. The Component

You write standard JSX:

```tsx
function Counter() {
  const [count, setCount] = createSignal(0);
  return (
    <button onClick={() => setCount((c) => c + 1)} style={{ "background-color": "red" }}>
      Count: {count()}
    </button>
  );
}
```

### 2. The Translation (Runtime)

When the signal updates, our Custom Renderer intercepts the changes:

1.  **Virtual DOM Update:** SolidJS detects the text change.
2.  **OpCode Generation:** The renderer generates a `SET_TEXT` opcode.
3.  **Binary Encoding:**
    ```typescript
    // Pseudo-code of what happens internally
    buffer.writeU8(OP_SET_TEXT); // 0x02
    buffer.writeU32(nodeId); // 0x0A
    buffer.writeString("Count: 1");
    ```
4.  **Flush:** At the end of the frame, `__alloy_flush()` sends the buffer to Rust.

---

## 🛠️ Internal Architecture

### The `GenNode`

Instead of an `HTMLElement`, we create `GenNode` objects. These are lightweight virtual nodes that hold:

- `id`: Unique integer for Rust synchronization.
- `styles`: Cached style map.
- `eventListeners`: Local registry for JS callbacks.

### The Protocol (Binary Writer)

We use a custom `Uint8Array` writer for efficient binary serialization without external dependencies.

| OpCode | Name           | Payload                                      |
| :----- | :------------- | :------------------------------------------- |
| `0x01` | `CREATE_NODE`  | `ID (u32)`, `Tag (String)`                   |
| `0x02` | `SET_TEXT`     | `ID (u32)`, `Text (String)`                  |
| `0x03` | `SET_STYLE`    | `ID (u32)`, `Key (String)`, `Value (String)` |
| `0x04` | `APPEND_CHILD` | `ParentID (u32)`, `ChildID (u32)`            |
| `0x05` | `SET_ROOT`     | `ID (u32)` `(Root node ID)`                  |
| `0x06` | `ADD_LISTENER` | `ID (u32)`, `EventName (String)`             |

---

## 🎨 Supported CSS Properties

_The Rust engine currently implements a subset of CSS via GPUI._

- **Layout:** `display`, `flex-direction`, `justify-content`, `align-items`, `gap`, `padding`, `margin`.
- **Visuals:** `background-color` (Hex only), `border-radius`, `color`.
- **Typography:** `font-size`, `font-weight`.

---

## 📦 Building

The build process produces a single JS bundle that is embedded into the Rust binary.

```bash
# Install dependencies
npm install

# Build for embedding (Outputs to ./dist/alloy-quickjs.js)
npm run build
```

## ⚠️ Limitations

- **No DOM API:** `document.querySelector` or `window.localStorage` will not work.
- **Styles:** Shorthand styles (e.g., `border: 1px solid red`) are not yet parsed. Use individual properties.
- **Layout:** Only Flexbox is supported currently.
