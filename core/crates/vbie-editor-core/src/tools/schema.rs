//! Agent tool descriptions and JSON input schemas, shared by browser and MCP hosts.

use serde_json::{Value as Json, json};

fn def(name: &str, description: &str, properties: Json, required: &[&str]) -> Json {
    json!({"name": name, "description": description, "inputSchema": {
        "type": "object", "properties": properties, "required": required,
        "additionalProperties": false,
    }})
}

fn steps(min_items: u8) -> Json {
    json!({
        "type": "array",
        "minItems": min_items,
        "maxItems": 16,
        "items": {
            "type": "object",
            "required": ["kind"],
            "properties": {
                "kind": {"enum": ["advance", "pointer", "setBool", "setNumber", "fireTrigger"]},
                "dt": {"type": "number", "minimum": 0, "maximum": 60},
                "event": {"enum": ["down", "up", "move", "leave", "enter", "exit"]},
                "x": {"type": "number"},
                "y": {"type": "number"},
                "name": {"type": "string"},
                "value": {}
            }
        }
    })
}

pub fn tool_definitions() -> Json {
    let empty = json!({});
    let id = json!({"type":"integer", "minimum":0, "maximum":u32::MAX});
    let pose = json!({"animation":id, "time":{"type":"number"}});
    let key = json!({"oneOf":[{"type":"string"},{"type":"integer","minimum":0,"maximum":65535}]});
    let mut command = crate::command_schema();
    let definitions = command
        .as_object_mut()
        .and_then(|object| object.remove("$defs"))
        .unwrap_or_else(|| json!({}));
    let mut apply_commands = def(
        "apply_commands",
        "Apply up to 256 validated editor commands atomically. Supports optional symbolic \"$ref\" strings (e.g. \"ref\": \"$btn\" on commands/objects or \"id\": \"$btn\" inside create objects) that auto-allocate unused IDs and resolve across later commands in the same batch; returns created IDs, refs map, and nextFreeId.",
        json!({"commands":{"type":"array","maxItems":256,"items":command}}),
        &["commands"],
    );
    apply_commands["inputSchema"]["$defs"] = definitions;
    // Nested under `interpolation`, its `$defs` would not resolve: they move to the tool's root below.
    let mut interpolation = schemars::schema_for!(crate::Interpolation).to_value();
    let interpolation_defs = interpolation
        .as_object_mut()
        .and_then(|object| object.remove("$defs"));
    let point = json!({"type":"array","items":{"type":"number","minimum":0,"maximum":1},"minItems":2,"maxItems":2});
    let at = json!({"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2});
    let reference = json!({"type":"integer","minimum":0,"maximum":4});
    let trace_parts = json!({
        "type":"array", "maxItems":crate::raster_semantics::MAX_TRACE_PARTS,
        "items":{"type":"object","additionalProperties":false,"required":["name","colors"],"properties":{
            "name":{"type":"string","minLength":1,"maxLength":128},
            "colors":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"string","pattern":"^#[0-9a-fA-F]{6}$"}},
            "pivot":point,
            "within":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"number","minimum":0,"maximum":1}}
        }}
    });
    Json::Array(vec![
        def(
            "get_document_summary",
            "Compact document tree and animation keys",
            empty.clone(),
            &[],
        ),
        def(
            "get_selection",
            "IDs selected by the host editor",
            empty.clone(),
            &[],
        ),
        def(
            "query_nodes",
            "Scene nodes and posed bounds",
            json!({
                "typeName":{"type":"string"}, "nameContains":{"type":"string"},
                "animation":id, "time":{"type":"number"}
            }),
            &[],
        ),
        def(
            "get_animation",
            "One animation and its keyed properties",
            json!({"id":id}),
            &["id"],
        ),
        def(
            "get_state_machines",
            "State machines, layers, inputs and transitions",
            empty.clone(),
            &[],
        ),
        def(
            "get_rig",
            "Bones, skins and constraints at a pose",
            pose.clone(),
            &[],
        ),
        def(
            "render_frame",
            "Render one frame as PNG",
            json!({
                "animation":id, "time":{"type":"number"},
                "width":{"type":"integer","minimum":1,"maximum":8192},
                "height":{"type":"integer","minimum":1,"maximum":8192}
            }),
            &["width", "height"],
        ),
        def(
            "render_strip",
            "Render evenly spaced PNG frames side by side, by default over the whole animation",
            json!({
                "animation":id, "from":{"type":"number"}, "to":{"type":"number"},
                "count":{"type":"integer","minimum":1,"maximum":16},
                "width":{"type":"integer","minimum":1,"maximum":8192},
                "height":{"type":"integer","minimum":1,"maximum":8192}
            }),
            &["count", "width", "height"],
        ),
        apply_commands,
        def(
            "create_shape",
            "Create a rectangle, ellipse, polygon or star shape",
            json!({"parentId":id,"kind":{"enum":["rect","ellipse","polygon","star"]},
                "rect":{"type":"array","items":{"type":"number"},"minItems":4,"maxItems":4},
                "index":{"type":"integer","minimum":0}}),
            &["parentId", "kind", "rect"],
        ),
        def(
            "set_property",
            "Set one validated object property",
            json!({"id":id,"key":key,"value":{}}),
            &["id", "key", "value"],
        ),
        {
            let mut tool = def(
                "add_keyframes",
                "Set up to 256 animation keyframes as one batch. Omitted interpolation defaults to cubic ease-in-out (0.42, 0, 0.58, 1); pass {\"type\":\"linear\"} explicitly for linear motion.",
                json!({"animationId":id,"keyframes":{"type":"array","maxItems":256,"items":{
                    "type":"object","properties":{"id":id,"key":key,"time":{"type":"number"},"value":{},"interpolation":interpolation.clone()},
                    "required":["id","key","time","value"],"additionalProperties":false}}}),
                &["animationId", "keyframes"],
            );
            if let Some(ref defs) = interpolation_defs {
                tool["inputSchema"]["$defs"] = defs.clone();
            }
            tool
        },
        {
            let mut tool = def(
                "set_interpolation",
                "Set easing on up to 256 keyframes",
                json!({"ids":{"type":"array","maxItems":256,"items":id},
                    "interpolation":interpolation}),
                &["ids", "interpolation"],
            );
            if let Some(defs) = interpolation_defs {
                tool["inputSchema"]["$defs"] = defs;
            }
            tool
        },
        def(
            "create_state_machine",
            "Create a state machine with a default layer and states",
            json!({"name":{"type":"string"}}),
            &[],
        ),
        def(
            "add_transition",
            "Create a transition between states in one layer; add conditions with apply_commands",
            json!({"fromId":id,"toId":id,"duration":{"type":"number"},
                "exitTime":{"type":"number","minimum":0,"description":"Fraction of the source animation's duration, not seconds: 1 leaves when the animation ends, 0.5 half-way, above 1 only counts passes of a loop. Omit or 0 for no wait."},
                "interruptible":{"type":"boolean"}}),
            &["fromId", "toId"],
        ),
        def(
            "validate",
            "Check document structure, minimum runtime, and motion lint warnings (linear, abrupt, loopSeam, tiny, noSecondary, exitTime; capped at 32 warnings plus totalWarnings)",
            empty,
            &[],
        ),
        def(
            "perf_report",
            "Measure one fresh frame draw list",
            pose,
            &[],
        ),
        def(
            "quality_report",
            "Measure draft quality (at most 16 renders, each up to 512x512): jointGaps (minimum alpha at child bone joints across extreme frames), aliasing (1x vs 2x-downsampled edge discrepancy), stillness (frozen intervals across the animation), and fidelity (palette distance vs attached still reference when provided). Run before validate and fix failing metrics.",
            json!({
                "animation": id,
                "width": {"type": "integer", "minimum": 16, "maximum": 512},
                "height": {"type": "integer", "minimum": 16, "maximum": 512},
                "referenceIndex": reference
            }),
            &[],
        ),
        def(
            "import_svg",
            "Import inline SVG as editable groups and paths on the active artboard; best for UI, geometric VFX, or vector art without an attached raster character reference. Returns the root ID and import report",
            json!({"svg":{"type":"string","maxLength":super::MAX_TOOL_SVG_BYTES},
                "name":{"type":"string"}, "at":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2}}),
            &["svg", "name"],
        ),
        def(
            "trace_reference",
            "Trace a flat-color attached still image by zero-based reference index into editable curved paths. Use analyze_reference with the same color count to assign measured swatches to named parts; each part becomes one group, and colors not listed stay as unnamed color-RRGGBB groups. A pivot is [x,y] in 0..1 of the reference image (as analyze_reference reports bounds) and becomes the group's origin, e.g. a shackle's hinge. Use within [x,y,width,height] in the same 0..1 coordinates to select the centers of individual connected regions when parts share a color. Specks under 4 px take their neighbors' color and transparent holes under about 2 px close.",
            json!({"referenceIndex":reference,"name":{"type":"string"},"at":at,
                "colors":{"type":"integer","minimum":2,"maximum":16},"parts":trace_parts}),
            &["referenceIndex", "name"],
        ),
        def(
            "analyze_reference",
            "Inspect an attached still image by zero-based reference index. Returns dominant hex colors and pixel bounds [x,y,width,height] for up to 32 connected regions. Pass an earlier analysis as compareTo with named parts to compare normalized bounds across two states; listing the first image's swatches is enough, since each region matches the closest listed swatch within 24 RGB units. Only the 32 largest regions of each analysis are compared, so a small part may report removed.",
            json!({"referenceIndex":reference,"colors":{"type":"integer","minimum":2,"maximum":16},
                "parts":trace_parts,
                "compareTo":{"type":"object","required":["width","height","regions"],"properties":{
                    "width":{"type":"integer","minimum":1,"maximum":512},
                    "height":{"type":"integer","minimum":1,"maximum":512},
                    "regions":{"type":"array","maxItems":32,"items":{"type":"object","required":["color","bounds"],"properties":{
                        "color":{"type":"string","pattern":"^#[0-9a-fA-F]{6}$"},
                        "bounds":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"integer","minimum":0,"maximum":512}}
                    }}}
                }}
            }),
            &["referenceIndex"],
        ),
        def(
            "import_reference_parts",
            "Primary tool for attached illustrated characters, mascots, or painted artwork: removes edge background and slices the still image into faithful transparent PNG layers on pivot bones. Always pass fit (\"artboard\" for the active artboard inset by 10%, or {\"width\":w,\"height\":h} in artboard units) so parts are resampled at up to 2x display resolution and the group stays at scale 1; never scale the imported group below 0.5. Supply named clockwise or counterclockwise polygon outlines and pivots in normalized image coordinates, putting a parent region before its children (or pass an empty regions array for automatic silhouette split). Each drawing pixel goes to exactly one part: a child's outline may run a few pixels wide (pixels near its edge are split at the color edge), and every parent keeps underpaint beneath its children. Child pivots within 12% of the child's size automatically snap to the parent contact centroid (reported per part as pivotSource: \"joint\" | \"model\", with pivotDistance in artboard units when fitted, pixels otherwise, when kept at the model pivot). Returns the root group ID, display width/height, and created bone/image IDs.",
            json!({"referenceIndex":reference,"name":{"type":"string"},"at":at,
            "fit":{"oneOf":[
                {"type":"string","const":"artboard"},
                {"type":"object","additionalProperties":false,"required":["width","height"],"properties":{
                    "width":{"type":"number","minimum":1,"maximum":8192},
                    "height":{"type":"number","minimum":1,"maximum":8192}
                }}
            ]},
            "regions":{"type":"array","maxItems":crate::raster_parts::MAX_PARTS,"items":{
                "type":"object","additionalProperties":false,"required":["name","outline"],
                "properties":{"name":{"type":"string","maxLength":128},"outline":{"type":"array","items":point,
                    "minItems":3,"maxItems":crate::raster_parts::MAX_POINTS},"pivot":point,
                    "parent":{"type":"integer","minimum":0,"maximum":15}}
            }}}),
            &["referenceIndex", "name", "regions"],
        ),
        def(
            "rig_character",
            "Primary one-call tool for illustrated characters, mascots, or creatures from an attached still reference. Runs in ONE atomic undo step: fitted import (at up to 2x display size, group stays at scale 1), edge matte, ownership + underpaint, automatic joint pivot snapping, seam feathering, and automatic 2-bone bend chains + format 1.7 skinned meshes on elongated parts (aspect ratio > 2.5) or parts named like limbs, arms, legs, tails, ears, hair, wings, ribbons, or capes (unless mesh is \"none\"). parent accepts either a zero-based index or a unique earlier part's name; child parts attach to the parent's root boneId (while bendBoneIds deform the parent's mesh). Returns the root group ID, bone tree (including bendBoneIds for meshed parts), mesh summaries, skippedMeshes, and any upscale warning. Keep import_reference_parts for non-character or custom layouts.",
            json!({
                "referenceIndex": reference,
                "name": {"type": "string"},
                "at": at,
                "fit": {"oneOf": [
                    {"type": "string", "const": "artboard"},
                    {"type": "object", "additionalProperties": false, "required": ["width", "height"], "properties": {
                        "width": {"type": "number", "minimum": 1, "maximum": 8192},
                        "height": {"type": "number", "minimum": 1, "maximum": 8192}
                    }}
                ]},
                "mesh": {"enum": ["auto", "none"]},
                "parts": {"type": "array", "minItems": 1, "maxItems": crate::raster_parts::MAX_PARTS, "items": {
                    "type": "object", "additionalProperties": false, "required": ["name", "outline"],
                    "properties": {
                        "name": {"type": "string", "maxLength": 128},
                        "outline": {"type": "array", "items": point, "minItems": 3, "maxItems": crate::raster_parts::MAX_POINTS},
                        "pivot": point,
                        "parent": {"oneOf": [
                            {"type": "integer", "minimum": 0, "maximum": 15},
                            {"type": "string", "maxLength": 128}
                        ]}
                    }
                }}
            }),
            &["referenceIndex", "name", "fit", "parts"],
        ),
        def(
            "import_reference_svg",
            "Import an attached SVG reference by zero-based index exactly, as editable vector groups and paths on the active artboard. Always prefer this over trace_reference, import_reference_parts or redrawing when the reference is an SVG file; then animate the imported groups. Returns the root group ID and import report",
            json!({"referenceIndex":reference,"name":{"type":"string"},"at":at}),
            &["referenceIndex", "name"],
        ),
        def(
            "clone_subtree",
            "Clone an existing node subtree 1..=32 times (max 1024 created objects) in one atomic undo step with per-clone overrides (name, x, y, scaleX, scaleY, rotation, opacity, text, fillColor, strokeColor, effectColor, byName). Ideal for repeated UI buttons, cards, or particles.",
            json!({
                "sourceId": id,
                "parentId": id,
                "count": {"type": "integer", "minimum": 1, "maximum": super::clone::MAX_CLONE_COUNT},
                "overrides": {
                    "type": "array",
                    "maxItems": super::clone::MAX_CLONE_COUNT,
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "properties": {
                            "name": {"type": "string"},
                            "x": {"type": "number"},
                            "y": {"type": "number"},
                            "scaleX": {"type": "number"},
                            "scaleY": {"type": "number"},
                            "rotation": {"type": "number"},
                            "opacity": {"type": "number"},
                            "text": {"type": "string"},
                            "fillColor": {"type": "string"},
                            "strokeColor": {"type": "string"},
                            "effectColor": {"type": "string"},
                            "byName": {
                                "type": "object",
                                "additionalProperties": {
                                    "type": "object",
                                    "additionalProperties": true
                                }
                            }
                        }
                    }
                }
            }),
            &["sourceId", "count"],
        ),
        def(
            "measure_text",
            "Measure exact shaped text width, height, baseline, and line count using the embedded font (or deterministic fallback if no font is embedded yet). Call before positioning icons next to labels to avoid overlap.",
            json!({
                "text": {"type": "string", "maxLength": 16384},
                "fontId": id,
                "fontSize": {"type": "number", "exclusiveMinimum": 0},
                "lineHeight": {"type": "number", "exclusiveMinimum": 0},
                "letterSpacing": {"type": "number"},
                "maxWidth": {"type": "number", "minimum": 0}
            }),
            &["text", "fontSize"],
        ),
        def(
            "get_visual_bounds",
            "Return exact artboard-space visual bounding boxes (x, y, width, height, centerX, centerY) and their union for 1..=256 node IDs at base or animated pose.",
            json!({
                "ids": {"type": "array", "items": id, "minItems": 1, "maxItems": 256},
                "animation": id,
                "time": {"type": "number"}
            }),
            &["ids"],
        ),
        def(
            "layout_nodes",
            "Align, distribute, stack horizontally/vertically with gap, arrange into a grid, or center nodes in the artboard in one atomic undo step using exact visual bounds. Use stackH to place icons next to text without overlap, and grid to arrange button/card grids cleanly.",
            json!({
                "ids": {"type": "array", "items": id, "minItems": 1, "maxItems": 128},
                "mode": {"enum": ["align", "distribute", "stackH", "stackV", "grid", "centerInArtboard"]},
                "align": {"type": "string"},
                "gap": {"type": "number"},
                "rowGap": {"type": "number"},
                "columns": {"type": "integer", "minimum": 1, "maximum": 128}
            }),
            &["ids", "mode"],
        ),
        def(
            "render_state_machine",
            "Replay 1..=16 interactive state machine steps (advance, pointer down/up/move/leave, setBool, setNumber, fireTrigger) on a fresh runtime instance and return a side-by-side PNG filmstrip to visually verify hover/press/active transitions.",
            json!({
                "machine": {"type": "string"},
                "width": {"type": "integer", "minimum": 1, "maximum": 8192},
                "height": {"type": "integer", "minimum": 1, "maximum": 8192},
                "steps": steps(1)
            }),
            &["steps", "width", "height"],
        ),
        def(
            "verify_motion",
            "Sample 2..=16 exact animation times or replay 2..=16 interactive steps. Default output is a report of neighboring premultiplied RGBA mean differences in permille and jumps strictly above thresholdPermille (default 50), with zero-based frame indices. Set output to strip to see the same frames as PNG. Pointer coordinates are in the requested frame viewport.",
            json!({
                "animation": id, "times": {"type":"array","minItems":2,"maxItems":16,"items":{"type":"number"}},
                "machine": {"type":"string"}, "steps": steps(2),
                "width": {"type":"integer","minimum":1,"maximum":8192},
                "height": {"type":"integer","minimum":1,"maximum":8192},
                "thresholdPermille": {"type":"integer","minimum":0,"maximum":1000},
                "output": {"enum":["report","strip"]}
            }),
            &["width", "height"],
        ),
        def(
            "animate_preset",
            "Apply an expressive, eased (cubic/spring) motion preset to 1..=32 target nodes with optional stagger delay in one atomic undo step. Entrances: fadeIn, popIn, slideUp, overshoot (drops in with overshoot). Emphasis: pulseGlow, hoverLift, pressSquish, squashStretch, anticipation (wind-up then release), shake (small horizontal jitter), twinkle (scale/opacity sparkle; put it in a looping animation). Effects: radialBurst (targets fly out from center to their current positions, spinning 90 degrees), suckIn (targets shrink into center), shockwave (target grows while fading out), drawOn (every stroke of the target draws on, then retracts), borderSweep (a stroke's trim offset 0..1); both add a missing TrimPath. Loops: wiggle (seeded x/y/rotation jitter, 6 px and 0.06 rad at intensity 1, first key equals last) and flicker (seeded opacity between 40% and 100% of the base); put them in a looping animation, one target each or several for different motion. Character rig presets (intensity 0..1, seamless loops): breathe (chest/body 2.4 s), blink (eyes 120 ms, seeded 3-4 s), idleSway (root +/-2 deg, 3 s), tailWag (chain with ~60 ms spring lag), earFlick (snap + overshoot), hop (anticipation/apex/land squash), nod (head dip + lift), wave (arm chain with spring overlap). Set originX/originY first for squash, stretch and anticipation.",
            json!({
                "animationId": id,
                "targets": {"type": "array", "items": id, "minItems": 1, "maxItems": 32},
                "preset": {"enum": ["fadeIn", "popIn", "slideUp", "pulseGlow", "hoverLift", "pressSquish", "borderSweep",
                    "squashStretch", "anticipation", "overshoot", "shake", "radialBurst", "twinkle", "suckIn", "shockwave", "drawOn",
                    "wiggle", "flicker",
                    "breathe", "blink", "idleSway", "tailWag", "earFlick", "hop", "nod", "wave"]},
                "startTime": {"type": "number", "minimum": 0},
                "duration": {"type": "number", "minimum": 0.01, "maximum": 60},
                "stagger": {"type": "number", "minimum": 0, "maximum": 5},
                "intensity": {"type": "number", "minimum": 0.0, "maximum": 3.0},
                "center": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "seed": {"type": "integer", "minimum": 0}
            }),
            &["animationId", "targets", "preset", "duration"],
        ),
        def(
            "build_interaction",
            "Build a toggle (click switches), hover (enter/exit) or press (down/up) interaction in one undo step: a StateMachine with a bool input, pointer listeners on targetId, off and on animation states joined by interruptible transitions both ways, an optional rest pose at load, and an optional loop animation on a second layer that plays while the input is true. Create the animations first. Returns the state machine, input, layer and state ids.",
            json!({
                "kind": {"enum": ["toggle", "hover", "press"]},
                "targetId": id,
                "onAnimationId": id,
                "offAnimationId": id,
                "restAnimationId": id,
                "loopAnimationId": id,
                "name": {"type": "string", "maxLength": 64},
                "inputName": {"type": "string", "maxLength": 64},
                "transitionDuration": {"type": "number", "minimum": 0, "maximum": 2}
            }),
            &["kind", "targetId", "onAnimationId", "offAnimationId"],
        ),
        def(
            "morph_path",
            "Morph a PointsPath into the outline of another PointsPath, even with a different vertex count, in one undo step. Both outlines are resampled to `samples` points (3..=48, default 32) by arc length; a closed target starts at its point nearest the source's start. The source path's vertices are replaced by the samples, each keyed from the source outline at startTime to the target outline at startTime + duration (easing defaults to easeInOut). Both paths are read in their own local space: keep them in the same Shape or at the same position, and hide the target.",
            json!({
                "animationId": id, "pathId": id, "targetPathId": id,
                "startTime": {"type": "number", "minimum": 0},
                "duration": {"type": "number", "exclusiveMinimum": 0},
                "samples": {"type": "integer", "minimum": 3, "maximum": 48},
                "interpolation": {"type": "object"}
            }),
            &["animationId", "pathId", "targetPathId", "duration"],
        ),
        def(
            "repeat_node",
            "Repeat a node count times in total (2..=33, the source included) in one undo step: layout ring (radius, center defaulting to the middle of the source, where the ring then stands, rotate to face outward), grid (columns, spacing [dx,dy]) or line (spacing). With animationId, every copy gets the source node's own keys in that animation, x/y offset to its place, rotation turned with it, and times shifted by delay x its index, so one motion ripples through the copies; keep the last shifted key within the animation duration.",
            json!({
                "sourceId": id, "count": {"type": "integer", "minimum": 2, "maximum": 33},
                "layout": {"enum": ["ring", "grid", "line"]},
                "radius": {"type": "number"}, "center": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "rotate": {"type": "boolean"}, "columns": {"type": "integer", "minimum": 1},
                "spacing": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "animationId": id, "delay": {"type": "number", "minimum": 0}
            }),
            &["sourceId", "count", "layout"],
        ),
        def(
            "particle_burst",
            "Burst particles cloned from one template node (count 2..=33 in total, the template included) in one undo step. Each particle flies from center (default: the template position) at a seeded speed in [min,max] px/s and angle in [from,to] radians (0 points right, clockwise), falls with gravity (px/s^2), spins up to spin rad/s either way, scales to shrink and fades out over lifetime seconds from startTime; before startTime it is hidden. Make the template small (a dot, a star, a confetti strip); the same seed gives the same burst.",
            json!({
                "sourceId": id, "count": {"type": "integer", "minimum": 2, "maximum": 33}, "animationId": id,
                "startTime": {"type": "number", "minimum": 0}, "lifetime": {"type": "number", "exclusiveMinimum": 0},
                "center": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "speed": {"type": "array", "items": {"type": "number", "minimum": 0}, "minItems": 2, "maxItems": 2},
                "angle": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "spin": {"type": "number"}, "gravity": {"type": "number"}, "shrink": {"type": "number", "minimum": 0},
                "seed": {"type": "integer", "minimum": 0}
            }),
            &["sourceId", "count", "animationId", "lifetime"],
        ),
        def(
            "follow_through",
            "Bake follow-through (secondary motion) in one undo step: a damped spring chases the driver's animated number `key` (default rotation) between startTime and endTime (default the whole animation) and the follower's `followerKey` (default the same key) gets linear keys at fps. inherit true (default) is for a follower that is a child of the driver: it keys only the lag, so a tail, antenna, ear or hair strand trails the turn, swings past and settles. inherit false keys the whole trailing motion for a free node. gain scales the motion (e.g. rotation radians to pixels). Lower damping swings more; higher stiffness follows tighter. Keys are offsets from the follower's animated value at startTime and replace its keys on that property within the range.",
            json!({
                "animationId": id, "driverId": id, "followerId": id,
                "key": {"type": "string"}, "followerKey": {"type": "string"},
                "inherit": {"type": "boolean"}, "gain": {"type": "number"},
                "stiffness": {"type": "number", "exclusiveMinimum": 0, "maximum": 10000}, "damping": {"type": "number", "minimum": 0, "maximum": 1000},
                "startTime": {"type": "number", "minimum": 0}, "endTime": {"type": "number", "exclusiveMinimum": 0},
                "fps": {"type": "number", "exclusiveMinimum": 0, "maximum": 120}
            }),
            &["animationId", "driverId", "followerId"],
        ),
        def(
            "motion_blur",
            "Add a LayerBlur to a moving node and key its blurRadius from the node's own animated x/y speed (radius = strength x px/s, capped at maxRadius) between startTime and endTime (default the whole animation), in one undo step. Fast moves smear and the blur clears at rest. Call it on the node whose x/y is keyed; call it once per node.",
            json!({
                "animationId": id, "id": id,
                "strength": {"type": "number", "exclusiveMinimum": 0}, "maxRadius": {"type": "number", "exclusiveMinimum": 0},
                "startTime": {"type": "number", "minimum": 0}, "endTime": {"type": "number", "exclusiveMinimum": 0},
                "fps": {"type": "number", "exclusiveMinimum": 0, "maximum": 120}
            }),
            &["animationId", "id"],
        ),
        def(
            "sheen",
            "Sweep a glossy highlight band across a Shape once, in one undo step: adds a second fill above its existing fills whose linear gradient (clear, color at opacity, clear) crosses the shape's own bounds from startTime over duration along angle (radians, 0 = left to right; default a slight diagonal). width is the band width (default 40% of the larger side). The band stays inside the shape's outline.",
            json!({
                "animationId": id, "id": id,
                "startTime": {"type": "number", "minimum": 0}, "duration": {"type": "number", "exclusiveMinimum": 0},
                "angle": {"type": "number"}, "width": {"type": "number", "exclusiveMinimum": 0},
                "color": {"type": "string", "pattern": "^#[0-9A-Fa-f]{6}$"}, "opacity": {"type": "number", "minimum": 0, "maximum": 1}
            }),
            &["animationId", "id"],
        ),
        def(
            "import_figma",
            "Import Figma REST or Plugin JSON as one Group preserving frames with Auto Layout, native shapes, vector paths, text, gradients, and v1.6 effects in one undo step.",
            json!({
                "json": {"type": "string", "minLength": 2, "maxLength": 1048576},
                "name": {"type": "string", "minLength": 1},
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}
            }),
            &["json", "name"],
        ),
        def(
            "mesh_image_part",
            "Build a skinned format 1.7 triangle Mesh under an Image node from its alpha silhouette in one undo step, enabling smooth bending for limbs, tails, ears, hair, ribbons, and capes instead of rigid rotation. Limits: 1..=4 unique Bone IDs, at most 512 vertices, solid silhouette without interior holes. density controls interior grid spacing (low 24 px, medium 16 px, high 10 px); falloff sets smooth inverse-distance weight spread across joints.",
            json!({
                "imageId": id,
                "boneIds": {"type": "array", "minItems": 1, "maxItems": crate::mesh_weights::MAX_MESH_BONES, "items": id},
                "density": {"enum": ["low", "medium", "high"]},
                "falloff": {"type": "number", "exclusiveMinimum": 0}
            }),
            &["imageId", "boneIds"],
        ),
        def(
            "draw_pixels",
            "Draw pixel art or a sprite animation from rows of characters in one undo step. palette maps one character to #RRGGBB; \".\" and space are transparent; every row of a frame has the same length (1..=64 cells per side). at is the sprite's center and pixelSize the side of one cell in artboard units (use a whole number so cells land on pixels). mirror true draws only the left half: the right half is its mirror image, the easy way to a symmetric face, character or gem. Pass frames instead of rows for sprite animation (up to 16, all the same size): they flip at fps with hold keys in a new looping animation, or in animationId until it ends. Edges stay sharp at any scale. Returns id, size, and with frames frameIds and animationId. Draw parts that move on their own as separate sprites.",
            json!({
                "name": {"type": "string", "minLength": 1, "maxLength": 256},
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                "pixelSize": {"type": "number", "minimum": 0.01, "maximum": 1000},
                "palette": {"type": "object", "additionalProperties": {"type": "string", "pattern": "^#[0-9A-Fa-f]{6}$"}, "minProperties": 1, "maxProperties": 32},
                "rows": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 64},
                "frames": {"type": "array", "minItems": 1, "maxItems": 16, "items": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 64}},
                "mirror": {"type": "boolean"},
                "fps": {"type": "number", "minimum": 0.5, "maximum": 60},
                "animationId": id
            }),
            &["name", "at", "pixelSize", "palette"],
        ),
        def(
            "brush_stroke",
            "Draw up to 64 hand-drawn strokes in one undo step; each becomes a filled outline whose width follows pressure and a seeded wobble. Points are [x, y] or [x, y, pressure 0..1] in artboard units and are joined by a smooth curve (repeat a corner point to keep it tight). brush: ink (tapered, for line art), marker (even width, blunt ends), pencil (two thin passes) or dry (separate bristles, for painted texture). wobble 0..1 (default 0.4) is how unsteady the hand is. closed joins the ends, and fill paints the inside slightly off the line. Give a stroke a name to find its group and animate it. boil {frames, fps, animationId?} redraws every stroke 2..6 times and flips through them so the line shimmers like hand-drawn animation. Strokes paint in order, so list back to front. Returns id, and with boil frameIds and animationId.",
            json!({
                "name": {"type": "string", "minLength": 1, "maxLength": 256},
                "strokes": {"type": "array", "minItems": 1, "maxItems": 64, "items": {
                    "type": "object", "additionalProperties": false, "required": ["points", "width", "color"],
                    "properties": {
                        "name": {"type": "string", "minLength": 1, "maxLength": 256},
                        "points": {"type": "array", "minItems": 2, "maxItems": 128,
                            "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 3}},
                        "width": {"type": "number", "minimum": 0.1, "maximum": 1000},
                        "color": {"type": "string", "pattern": "^#[0-9A-Fa-f]{6}$"},
                        "closed": {"type": "boolean"},
                        "fill": {"type": "string", "pattern": "^#[0-9A-Fa-f]{6}$"}
                    }
                }},
                "brush": {"enum": ["ink", "marker", "pencil", "dry"]},
                "wobble": {"type": "number", "minimum": 0, "maximum": 1},
                "seed": {"type": "integer", "minimum": 0},
                "boil": {"type": "object", "additionalProperties": false, "properties": {
                    "frames": {"type": "integer", "minimum": 2, "maximum": 6},
                    "fps": {"type": "number", "minimum": 1, "maximum": 24},
                    "animationId": id
                }}
            }),
            &["name", "strokes"],
        ),
        def(
            "place_icon",
            "Place one of vbie's ready-made icons as editable paths in one undo step. at is the middle of the icon in artboard units; size is the square it is drawn in, and the icon itself is smaller (a phone is narrow, a minus flat), so use get_visual_bounds to line things up with it. Prefer it over drawing a common symbol yourself. Returns {id} of a Group with its pivot in the middle, which moves, scales and animates as one; most are strokes, so drawOn works on them, but solid ones are fills.",
            json!({
                "name": {"enum": super::draw::icon_names()}, "at": at,
                "size": {"type": "number", "minimum": 1, "maximum": 10000},
                "color": {"type": "string", "pattern": "^#[0-9A-Fa-f]{6}$"}
            }),
            &["name", "at", "size"],
        ),
        def(
            "draw_line",
            "Draw a straight line or an arrow in one undo step: a Shape with a round stroke whose head grows with thickness. Coordinates are in the parent's space; parentId defaults to the active artboard. Returns {id}; drawOn animates it.",
            json!({
                "from": at, "to": at, "arrow": {"enum": ["none", "end", "both"]},
                "thickness": {"type": "number", "exclusiveMinimum": 0, "maximum": 1000},
                "color": {"type": "string", "pattern": "^#[0-9A-Fa-f]{6}$"},
                "name": {"type": "string", "minLength": 1, "maxLength": 256}, "parentId": id
            }),
            &["from", "to"],
        ),
        def(
            "arrange_nodes",
            "Flip layers about the middle of their common box, or change their stacking order among their siblings, in one undo step. axis moves the mirror (artboard x for flipHorizontal, y for flipVertical): to get the other wing, ear or arm, set the pivot of the finished one, clone_subtree it and flip the clone with axis at the middle of the body; the clone keeps the pivot, mirrored. Flip before animating; layers with place or scale keys return a warning.",
            json!({
                "ids": {"type": "array", "items": id, "minItems": 1, "maxItems": 256},
                "action": {"enum": ["flipHorizontal", "flipVertical", "bringToFront", "sendToBack", "bringForward", "sendBackward"]},
                "axis": {"type": "number"}
            }),
            &["ids", "action"],
        ),
        def(
            "copy_style",
            "Give layers the look of another layer in one undo step: its fills, strokes and effects replace theirs, so do it before animating: keys on the replaced ones (color, thickness, drawOn, blur) are deleted. A Text gives and takes only its color and effects; a Group or Image only effects.",
            json!({
                "sourceId": id,
                "targetIds": {"type": "array", "items": id, "minItems": 1, "maxItems": 256}
            }),
            &["sourceId", "targetIds"],
        ),
    ])
}
