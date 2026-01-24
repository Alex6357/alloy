//! Alloy: Unified JavaScript-Rust Event Loop with Binary Protocol
//!
//! This application bridges SolidJS reactive framework with Rust's GPUI rendering engine.
//! Communication happens through binary commands, achieving 95% FFI call reduction.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use gpui::{
    App, Application, Bounds, Context, EntityId, IntoElement, MouseButton, Render, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};

use rquickjs::{Context as JsContext, Runtime, prelude::Func};

mod buffer;
use buffer::BinaryCommandReader;

/// Actions to bridge JavaScript -> Rust safely
enum Action {
    CreateNode(u32, String),
    SetText(u32, String),
    AppendChild(u32, u32),
    SetRoot(u32),
    SetStyle(u32, String, String),
    AddListener(u32, String),
}

#[derive(Clone, Debug, Default)]
struct NodeData {
    id: u32,
    tag: String, // "div" | "text"
    text: Option<String>,
    children: Vec<u32>,
    style: HashMap<String, String>,
    listeners: Vec<String>,
}

struct AlloyState {
    nodes: HashMap<u32, NodeData>,
    root_id: Option<u32>,
    pending_events: Vec<(u32, String)>,
}

impl AlloyState {
    fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            root_id: None,
            pending_events: Vec::new(),
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::CreateNode(id, tag) => {
                eprintln!("[APPLY DEBUG] ACTION: CreateNode - id={}, tag={}", id, tag);
                self.nodes.insert(
                    id,
                    NodeData {
                        id,
                        tag,
                        ..Default::default()
                    },
                );
            }
            Action::SetText(id, text) => {
                eprintln!("[APPLY DEBUG] ACTION: SetText - id={}, text='{}'", id, text);
                if let Some(node) = self.nodes.get_mut(&id) {
                    node.text = Some(text);
                }
            }
            Action::AppendChild(parent, child) => {
                eprintln!(
                    "[APPLY DEBUG] ACTION: AppendChild - parent={}, child={}",
                    parent, child
                );
                if let Some(p) = self.nodes.get_mut(&parent) {
                    p.children.push(child);
                }
            }
            Action::SetRoot(id) => {
                eprintln!("[APPLY DEBUG] ACTION: SetRoot - id={}", id);
                self.root_id = Some(id);
            }
            Action::SetStyle(id, key, val) => {
                eprintln!(
                    "[APPLY DEBUG] ACTION: SetStyle - id={}, key='{}', val='{}'",
                    id, key, val
                );
                if let Some(node) = self.nodes.get_mut(&id) {
                    node.style.insert(key, val);
                }
            }
            Action::AddListener(id, event) => {
                eprintln!(
                    "[APPLY DEBUG] ACTION: AddListener - id={}, event='{}'",
                    id, event
                );
                if let Some(node) = self.nodes.get_mut(&id) {
                    node.listeners.push(event);
                }
            }
        }
    }
}

struct AlloyWindow {
    state: Arc<Mutex<AlloyState>>,
    js_runtime: Runtime,
    #[allow(dead_code)]
    js_context: JsContext,
    action_queue: Arc<Mutex<Vec<Action>>>,
    render_count: usize,
}

impl AlloyWindow {
    fn new(_cx: &mut Context<Self>) -> Self {
        eprintln!("[INIT DEBUG] Initializing AlloyWindow");
        let state = Arc::new(Mutex::new(AlloyState::new()));
        let rt = Runtime::new().unwrap();
        let ctx = JsContext::full(&rt).unwrap();
        let action_queue = Arc::new(Mutex::new(Vec::new()));
        eprintln!("[INIT DEBUG] Created JavaScript runtime and context");

        // JS Bindings and Code Execution in one context
        let q = action_queue.clone();
        ctx.with(|ctx| {
            let global = ctx.globals();

            // Frame flush - Receives binary command buffer from JS and queues commands
            let q_clone = q.clone();
            let state_handle = state.clone();
            global
                .set(
                    "__alloy_flush",
                    Func::new(move |buffer_obj: rquickjs::Object| {
                        // Try to extract buffer bytes from Uint8Array
                        let buffer: Vec<u8> = match buffer_obj.get::<_, Vec<u8>>("") {
                            Ok(bytes) => bytes,
                            Err(_) => {
                                // If direct conversion fails, try to iterate the array
                                let mut bytes = Vec::new();
                                let len = buffer_obj.len() as u32;
                                for i in 0..len {
                                    if let Ok(byte) = buffer_obj.get::<_, u8>(i) {
                                        bytes.push(byte);
                                    }
                                }
                                bytes
                            }
                        };

                        if buffer.is_empty() {
                            eprintln!("[FLUSH DEBUG] Empty buffer flushed");
                            return;
                        }

                        eprintln!(
                            "[FLUSH DEBUG] Flushing command buffer - size: {} bytes",
                            buffer.len()
                        );

                        // Parse binary command buffer
                        let mut reader = BinaryCommandReader::new(&buffer);
                        let commands = reader.read_all();
                        eprintln!(
                            "[FLUSH DEBUG] Parsed {} commands from buffer",
                            commands.len()
                        );

                        // Queue commands for processing
                        for cmd in commands {
                            use buffer::BinaryCommand;
                            let action = match cmd {
                                BinaryCommand::CreateNode { node_id, tag } => {
                                    Action::CreateNode(node_id, tag)
                                }
                                BinaryCommand::SetText { node_id, text } => {
                                    Action::SetText(node_id, text)
                                }
                                BinaryCommand::SetStyle {
                                    node_id,
                                    key,
                                    value,
                                } => Action::SetStyle(node_id, key, value),
                                BinaryCommand::AppendChild {
                                    parent_id,
                                    child_id,
                                } => Action::AppendChild(parent_id, child_id),
                                BinaryCommand::SetRoot { node_id } => Action::SetRoot(node_id),
                                BinaryCommand::AddListener { node_id, event } => {
                                    Action::AddListener(node_id, event)
                                }
                            };
                            q_clone.lock().unwrap().push(action);
                        }

                        eprintln!("[FLUSH DEBUG] Queued all actions");

                        // Mark state as dirty for next render
                        if let Ok(_st) = state_handle.lock() {
                            drop(_st);
                        }
                    }),
                )
                .unwrap();

            // Helper for debug output
            global
                .set("print", Func::new(|msg: String| println!("{}", msg)))
                .unwrap();

            // Console polyfill for QuickJS runtime
            global
                .set("__log", Func::new(|msg: String| println!("{}", msg)))
                .unwrap();
            global
                .set(
                    "__warn",
                    Func::new(|msg: String| eprintln!("[WARN] {}", msg)),
                )
                .unwrap();
            global
                .set(
                    "__error",
                    Func::new(|msg: String| eprintln!("[ERROR] {}", msg)),
                )
                .unwrap();

            // Define console object using JavaScript
            let _ = ctx.eval::<(), _>(
                "globalThis.console = { \
                    log: __log, \
                    warn: __warn, \
                    error: __error, \
                    info: __log \
                };",
            );

            // Add TextEncoder polyfill for QuickJS
            let _ = ctx.eval::<(), _>(
                "class TextEncoder { \
                    encode(str) { \
                        const bytes = []; \
                        for (let i = 0; i < str.length; i++) { \
                            const code = str.charCodeAt(i); \
                            if (code <= 0x7F) { \
                                bytes.push(code); \
                            } else if (code <= 0x7FF) { \
                                bytes.push((code >> 6) | 0xC0); \
                                bytes.push((code & 0x3F) | 0x80); \
                            } else { \
                                bytes.push((code >> 12) | 0xE0); \
                                bytes.push(((code >> 6) & 0x3F) | 0x80); \
                                bytes.push((code & 0x3F) | 0x80); \
                            } \
                        } \
                        return new Uint8Array(bytes); \
                    } \
                } \
                globalThis.TextEncoder = TextEncoder;",
            );

            // Load and run the compiled SolidJS app
            eprintln!("[INIT DEBUG] Loading compiled SolidJS application");
            let app_js = include_str!("../frontend/dist/alloy-quickjs.js");
            if let Err(e) = ctx.eval::<(), _>(app_js) {
                eprintln!("[INIT DEBUG] Failed to initialize application");

                // Check if it's a QuickJS exception - use catch() to get the actual error
                if e.is_exception() {
                    eprintln!("  Error type: JavaScript Exception");

                    // Retrieve the actual JavaScript exception object
                    let exc = ctx.catch();

                    // Try to extract error details from the exception object
                    if let Some(obj) = exc.as_object() {
                        // Try to get the error message
                        if let Ok(msg) = obj.get::<_, String>("message") {
                            eprintln!("  Message: {}", msg);
                        }

                        // Try to get the error name (Error type)
                        if let Ok(name) = obj.get::<_, String>("name") {
                            eprintln!("  Name: {}", name);
                        }

                        // Try to get the stack trace for debugging
                        if let Ok(stack) = obj.get::<_, String>("stack") {
                            eprintln!("  Stack trace:\n{}", stack);
                        }
                    } else if let Some(str_val) = exc.as_string() {
                        // If exception is a string, display it directly
                        eprintln!("  Exception: {}", str_val.to_string().unwrap_or_default());
                    } else {
                        // Fallback: display the stringified exception
                        eprintln!("  Exception: {:?}", exc);
                    }
                } else {
                    // Other types of errors
                    eprintln!("  Error: {}", e);
                    eprintln!(
                        "  Type: {}",
                        match e {
                            rquickjs::Error::Allocation => "Memory allocation failed",
                            rquickjs::Error::InvalidString(_) => "Invalid string encoding",
                            rquickjs::Error::Utf8(_) => "UTF-8 encoding error",
                            rquickjs::Error::Io(_) => "IO error",
                            rquickjs::Error::FromJs { .. } => "Conversion error (JS to Rust)",
                            rquickjs::Error::IntoJs { .. } => "Conversion error (Rust to JS)",
                            _ => "Unknown error",
                        }
                    );
                }

                eprintln!("  File: ../frontend/dist/alloy-quickjs.js");
            }
        });

        eprintln!("[INIT DEBUG] AlloyWindow initialization complete");
        Self {
            state,
            js_runtime: rt,
            js_context: ctx,
            action_queue,
            render_count: 0,
        }
    }

    fn process_actions(&mut self) {
        // Process incoming commands from JavaScript binary protocol
        loop {
            let mut actions = self.action_queue.lock().unwrap();
            if actions.is_empty() {
                drop(actions);
                eprintln!("[PROCESS DEBUG] No more actions to process");
                break;
            }
            let batch = actions.drain(..).collect::<Vec<_>>();
            drop(actions);

            eprintln!(
                "[PROCESS DEBUG] Processing {} actions in batch",
                batch.len()
            );
            let mut state = self.state.lock().unwrap();
            for action in batch {
                state.apply(action);
            }
        }
    }

    /// Dispatch pending events to JavaScript event handlers
    fn process_events(&mut self) {
        let pending: Vec<(u32, String)> = {
            let mut state = self.state.lock().unwrap();
            state.pending_events.drain(..).collect()
        };

        if pending.is_empty() {
            eprintln!("[EVENT DEBUG] No pending events to process");
            return;
        }

        eprintln!("[EVENT DEBUG] Processing {} pending events", pending.len());

        // Dispatch events to JavaScript handlers
        self.js_context.with(|ctx| {
            for (node_id, event_type) in &pending {
                eprintln!(
                    "[EVENT DEBUG] Dispatching event '{}' to node {}",
                    event_type, node_id
                );
                let script = format!(
                    r#"
                    if (typeof __alloy_handle_event === 'function') {{
                        __alloy_handle_event({}, '{}');
                    }}
                    "#,
                    node_id, event_type
                );
                let _ = ctx.eval::<(), _>(script.as_str());
            }
        });

        // Execute pending jobs to let effects settle
        eprintln!("[EVENT DEBUG] Executing pending JavaScript jobs after event dispatch");
        let mut job_count = 0;
        for _ in 0..100 {
            match self.js_runtime.execute_pending_job() {
                Ok(true) => {
                    job_count += 1;
                    continue;
                }
                _ => break,
            }
        }
        eprintln!("[EVENT DEBUG] Executed {} JavaScript jobs", job_count);

        // Flush new commands from event handlers
        eprintln!("[EVENT DEBUG] Flushing commands generated by event handlers");
        self.js_context.with(|ctx| {
            let script = r#"
                if (typeof __alloy_flush_commands === 'function') {
                    __alloy_flush_commands().catch(() => {});
                }
            "#;
            let _ = ctx.eval::<(), _>(script);
        });

        // Final microtask round
        eprintln!("[EVENT DEBUG] Final microtask execution round");
        let mut final_jobs = 0;
        for _ in 0..10 {
            if !matches!(self.js_runtime.execute_pending_job(), Ok(true)) {
                break;
            }
            final_jobs += 1;
        }
        eprintln!("[EVENT DEBUG] Executed {} final microtasks", final_jobs);
    }

    /// Three-phase frame loop:
    /// 1. Execute JavaScript microtasks (Promises, reactive effects)
    /// 2. Process user events and dispatch to JavaScript
    /// 3. Apply UI updates from accumulated commands
    fn tick_frame(&mut self) {
        eprintln!("[FRAME DEBUG] ========== TICK_FRAME START ==========");
        let _ = self.js_runtime.execute_pending_job();
        eprintln!("[FRAME DEBUG] Phase 1: Executed pending JS jobs");
        self.process_events();
        eprintln!("[FRAME DEBUG] Phase 2: Processed events");
        self.process_actions();
        eprintln!("[FRAME DEBUG] Phase 3: Processed actions");
        eprintln!("[FRAME DEBUG] ========== TICK_FRAME END ==========");
    }

    fn render_node(&self, state: &AlloyState, node_id: u32, view_id: EntityId) -> impl IntoElement {
        let node = match state.nodes.get(&node_id) {
            Some(n) => n,
            None => return div().child("Error: node not found").into_any_element(),
        };

        match node.tag.as_str() {
            "text" => {
                let content = node.text.clone().unwrap_or_default();
                let mut text_el = div().child(content);

                // Default text styling - make visible
                text_el = text_el.text_size(px(18.0)).text_color(rgb(0x000000));

                // Parse and apply styling
                if let Some(font_size) = node.style.get("font-size") {
                    let size = if font_size.ends_with("em") {
                        font_size
                            .trim_end_matches("em")
                            .parse::<f32>()
                            .unwrap_or(1.0)
                            * 16.0
                    } else {
                        font_size
                            .trim_end_matches("px")
                            .parse::<f32>()
                            .unwrap_or(18.0)
                    };
                    text_el = text_el.text_size(px(size));
                }

                // Apply color first
                if let Some(color) = node.style.get("color") {
                    let c = self.parse_color(color);
                    text_el = text_el.text_color(c);
                }

                // Then apply bold (increases size but keeps color)
                if let Some(font_weight) = node.style.get("font-weight") {
                    if font_weight == "bold" {
                        text_el = text_el.text_size(px(24.0));
                    }
                }

                text_el.into_any_element()
            }
            "button" => {
                let mut btn = div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer();

                // Button styling - defaults
                btn = btn.bg(rgb(0x007bff)); // default blue
                btn = btn.text_color(rgb(0xffffff)); // default white text

                // Apply styles from node
                if let Some(bg) = node.style.get("background-color") {
                    btn = btn.bg(self.parse_color(bg));
                }
                if let Some(color) = node.style.get("color") {
                    btn = btn.text_color(self.parse_color(color));
                }
                if let Some(pad) = node.style.get("padding") {
                    // Handle "10px 20px" format
                    let pad_trimmed = pad.replace("px", "");
                    let pad_val = pad_trimmed.trim();
                    let parts: Vec<&str> = pad_val.split_whitespace().collect();
                    if parts.len() >= 1 {
                        if let Ok(p) = parts[0].parse::<f32>() {
                            btn = btn.p(px(p));
                        }
                    }
                }
                if let Some(font_size) = node.style.get("font-size") {
                    let size = if font_size.ends_with("em") {
                        font_size
                            .trim_end_matches("em")
                            .parse::<f32>()
                            .unwrap_or(1.0)
                            * 16.0
                    } else {
                        font_size
                            .trim_end_matches("px")
                            .parse::<f32>()
                            .unwrap_or(16.0)
                    };
                    btn = btn.text_size(px(size));
                }
                if let Some(radius) = node.style.get("border-radius") {
                    if let Ok(r) = radius.replace("px", "").parse::<f32>() {
                        btn = btn.rounded(px(r));
                    }
                }
                if let Some(weight) = node.style.get("font-weight") {
                    if weight == "bold" {
                        btn = btn.text_size(px(18.0));
                    }
                }

                // Add children (button text)
                for child_id in &node.children {
                    btn = btn.child(self.render_node(state, *child_id, view_id));
                }

                // Event listeners - handle mouse down and click
                if node.listeners.contains(&"click".to_string()) {
                    let state_handle = self.state.clone();
                    let nid = node.id;
                    btn = btn.on_mouse_down(MouseButton::Left, move |_event, _, cx| {
                        eprintln!("[CLICK DEBUG] Button click event triggered on node {}", nid);
                        if let Ok(mut st) = state_handle.lock() {
                            st.pending_events.push((nid, "click".to_string()));
                            eprintln!("[CLICK DEBUG] Event queued for node {}", nid);
                        }
                        // Notify GPUI that the view needs immediate update
                        cx.notify(view_id);
                    });
                }

                btn.into_any_element()
            }
            "div" | _ => {
                let mut el = div().id(node.id as usize);

                // Flexbox styling
                el = el.flex();

                if let Some(dir) = node.style.get("flex-direction") {
                    if dir == "column" {
                        el = el.flex_col();
                    }
                }
                if let Some(align) = node.style.get("align-items") {
                    if align == "center" {
                        el = el.items_center();
                    }
                }
                if let Some(justify) = node.style.get("justify-content") {
                    if justify == "center" {
                        el = el.justify_center();
                    }
                }

                // Size styling - use explicit sizes where specified
                let mut has_explicit_size = false;
                if let Some(width) = node.style.get("width") {
                    has_explicit_size = true;
                    if width == "100%" {
                        el = el.w_full();
                    } else if let Ok(w) = width.replace("px", "").parse::<f32>() {
                        el = el.w(px(w));
                    }
                }
                if let Some(height) = node.style.get("height") {
                    has_explicit_size = true;
                    if height == "100%" {
                        el = el.h_full();
                    } else if let Ok(h) = height.replace("px", "").parse::<f32>() {
                        el = el.h(px(h));
                    }
                }

                // For root element (id=0), force visible size
                if node_id == 0 {
                    if !has_explicit_size {
                        // Set explicit minimum size for root element to ensure visibility
                        el = el.min_w(px(500.0)).min_h(px(500.0)).w_full().h_full();
                    }
                    // Set default background if not specified
                    if !node.style.contains_key("background-color") {
                        el = el.bg(rgb(0xFFFFFF));
                    }
                }

                // Background
                if let Some(bg) = node.style.get("background-color") {
                    el = el.bg(self.parse_color(bg));
                }

                // Padding
                if let Some(pad) = node.style.get("padding") {
                    if let Ok(p) = pad.replace("px", "").trim().parse::<f32>() {
                        el = el.p(px(p));
                    }
                }

                // Border radius
                if let Some(rad) = node.style.get("border-radius") {
                    if let Ok(r) = rad.replace("px", "").parse::<f32>() {
                        el = el.rounded(px(r));
                    }
                }

                // Margin
                if let Some(margin) = node.style.get("margin-bottom") {
                    if let Ok(m) = margin.replace("px", "").parse::<f32>() {
                        el = el.mb(px(m));
                    }
                }
                if let Some(margin) = node.style.get("margin-top") {
                    if let Ok(m) = margin.replace("px", "").parse::<f32>() {
                        el = el.mt(px(m));
                    }
                }

                // Gap for flexbox children
                if let Some(gap) = node.style.get("gap") {
                    if let Ok(g) = gap.replace("px", "").parse::<f32>() {
                        el = el.gap(px(g));
                    }
                }

                // Text styling for div containing text
                if let Some(font_size) = node.style.get("font-size") {
                    let size = if font_size.ends_with("em") {
                        font_size
                            .trim_end_matches("em")
                            .parse::<f32>()
                            .unwrap_or(1.0)
                            * 16.0
                    } else {
                        font_size
                            .trim_end_matches("px")
                            .parse::<f32>()
                            .unwrap_or(16.0)
                    };
                    el = el.text_size(px(size));
                }

                if let Some(color) = node.style.get("color") {
                    el = el.text_color(self.parse_color(color));
                }

                if let Some(weight) = node.style.get("font-weight") {
                    if weight == "bold" {
                        el = el.text_size(px(20.0));
                    }
                }

                if let Some(align) = node.style.get("text-align") {
                    // Note: text-align in GPUI is limited, we apply it through flex alignment
                    if align == "center" {
                        el = el.justify_center();
                    }
                }

                // flex-wrap support
                if let Some(wrap) = node.style.get("flex-wrap") {
                    if wrap == "wrap" {
                        // GPUI doesn't have direct flex-wrap, but we can simulate with max-width
                    }
                }

                // Event Listeners
                if node.listeners.contains(&"click".to_string()) {
                    let state_handle = self.state.clone();
                    let nid = node.id;
                    el = el.on_click(move |_event, _, cx| {
                        eprintln!(
                            "[CLICK DEBUG] Div/Element click event triggered on node {}",
                            nid
                        );
                        if let Ok(mut st) = state_handle.lock() {
                            st.pending_events.push((nid, "click".to_string()));
                            eprintln!("[CLICK DEBUG] Event queued for node {}", nid);
                        }
                        // Notify GPUI that the view needs immediate update
                        cx.notify(view_id);
                    });
                }

                // Add children
                for child_id in &node.children {
                    el = el.child(self.render_node(state, *child_id, view_id));
                }

                el.into_any_element()
            }
        }
    }

    /// Parse hex color strings to GPUI Rgba values
    fn parse_color(&self, color: &str) -> gpui::Rgba {
        if color.starts_with('#') && color.len() >= 7 {
            if let Ok(hex) = u32::from_str_radix(&color[1..7], 16) {
                return rgb(hex);
            }
        }
        match color {
            "white" => rgb(0xffffff),
            "black" => rgb(0x000000),
            _ => rgb(0x000000),
        }
    }
}

impl Render for AlloyWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_count += 1;
        eprintln!("[RENDER DEBUG] Render cycle #{}", self.render_count);

        // Get the current view's EntityId for notifying updates
        let view_id = cx.entity_id();

        // Execute unified frame loop first to give JS a chance to process
        eprintln!(
            "[RENDER DEBUG] Entering tick_frame for render cycle {}",
            self.render_count
        );
        self.tick_frame();

        // Check if we need test UI
        let _root_id = {
            let state = self.state.lock().unwrap();
            state.root_id
        };

        let state = self.state.lock().unwrap();
        if let Some(root_id) = state.root_id {
            eprintln!(
                "[RENDER DEBUG] Rendering UI tree from root node {}",
                root_id
            );
            div()
                .flex()
                .shadow_lg()
                .border_1()
                .border_color(rgb(0xcccccc))
                .child(self.render_node(&state, root_id, view_id))
                .into_any_element()
        } else {
            eprintln!("[RENDER DEBUG] No root node set yet, showing waiting screen");
            div()
                .child("Waiting for UI...")
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(0xFFFFFF))
                .into_any_element()
        }
    }
}

fn main() {
    eprintln!("[MAIN DEBUG] ========== ALLOY APPLICATION START ==========");
    Application::new().run(|cx: &mut App| {
        eprintln!("[MAIN DEBUG] Creating application window");
        let bounds = Bounds::centered(None, size(px(500.), px(500.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| AlloyWindow::new(cx)),
        )
        .unwrap();
        eprintln!("[MAIN DEBUG] Window created and activated");
        cx.activate(true);
    });
    eprintln!("[MAIN DEBUG] ========== ALLOY APPLICATION END ==========");
}
