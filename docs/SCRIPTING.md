# Scripting

Scripts are what makes a game do its own things. Step 9a builds everything on the Rust side; the host that runs **C#**
comes in 9b and 9c. Until then Rust functions can be scripts (`NativeHost`), which is also how the tests work.

## The pieces

| Piece | What it does | Where |
|-------|--------------|-------|
| `Script` component | puts a script on an object, with its field values (what the Inspector edits) | `engine/src/scene` |
| lifecycle | decides when each event fires: Awake, OnEnable, Start, FixedUpdate, Update, OnCollisionEnter ... | `engine/src/lifecycle`, `docs/LIFECYCLE.md` |
| `ScriptApi` | the list of things a script can ask the engine for | `engine/src/script_api/interface.rs` |
| `GameWorld` | the real `ScriptApi`: works on the scene, physics, input and log of the running game | `engine/src/script_api/game_world.rs` |
| `ScriptSession` | runs the lifecycle for a host and delivers physics events | `engine/src/script_api/session.rs` |
| `ScriptHost` | the thing that actually calls a script (the C# host, or `NativeHost`) | `engine/src/lifecycle/runner.rs` |
| `NativeHost` | scripts written as Rust functions | `engine/src/script_api/native.rs` |

A host gets a `Dispatch` (which object, which component, which script, which event) and the `ScriptApi`:

```rust
fn invoke(&mut self, dispatch: &Dispatch, api: &mut dyn ScriptApi);
```

The C# host will call the method of the C# class (`Update()`, `OnCollisionEnter(other)` ...) and hand C# the same API
(as `Debug.Log`, `Transform.position`, `Input.GetKey` ...).

## What a script can do (`ScriptApi`)

- **Log**: `log(level, object, message)`. It shows in the Console panel.
- **Scene**: `find_object(name)`, `object_name`, `parent`, `children`, `is_active`, `set_active`, `destroy`.
- **Transform**: `position` / `set_position` (inside the parent), `world_position`, `rotation` / `set_rotation` (degrees),
  `scale` / `set_scale`. Moving an object also moves its physics body, so physics does not undo it.
- **Time and input**: `time()` (delta, fixed delta, elapsed, frame), `key_down` / `key_pressed` / `key_released`,
  `mouse_down` / `mouse_pressed`, `mouse_position`, `mouse_delta`, `scroll_delta`.
- **Physics**: `velocity`, `set_velocity`, `add_impulse`, `raycast`, `set_character_input` (walk and jump a character), `is_grounded`.
  Without physics these do nothing (false / None).
- **Script fields**: `script_field` and `set_script_field` for the values the Inspector shows.

Every method that changes something returns whether it worked.

## When things are called (per frame in Play mode)

1. For every physics step (1/60 s): **FixedUpdate**, the physics step, the new positions go into the scene, then
   **OnCollisionEnter / Exit / Stay** and **OnTriggerEnter / Exit / Stay** to the scripts of both objects (with the other object).
2. Once per frame: **Update**, **OnIK**, **LateUpdate**, **OnPreRender**.
3. The first time a script is seen: **Awake**, **OnEnable**, **Start**. Switching an object off gives **OnDisable**, removing it
   **OnDisable** then **OnDestroy**. Stop gives **OnApplicationQuit**, **OnDisable**, **OnDestroy**.

## Scripts in Rust (`NativeHost`)

```rust
let mut host = NativeHost::new();

host.register(script_asset, |dispatch, api| {
    if dispatch.event == LifecycleEvent::Update {
        let at = api.position(&dispatch.object).unwrap();
        api.set_position(&dispatch.object, Vec3::new(at.x + 1.0, at.y, at.z));
    }
});
```

One function handles every event of every instance of that script. Scripts with no registered function are ignored.
In the editor, scenes whose scripts have no host get a warning in the Console when Play starts (the C# host is not installed yet).

## Console

The **Console** panel shows what scripts wrote with `log`: black for messages, yellow for warnings, red for errors, with the
name of the object in brackets. **Clear** empties it. It keeps the last 1000 lines.

## What comes next

- **9b**: the C# host. It loads the .NET runtime, loads the compiled scripts, and calls their methods; the C# side of the
  API (`Debug`, `Transform`, `Input` ...) calls the functions above.
- **9c**: script assets (`.cs` files with a fixed uuid like pictures have), compiling the project's scripts, serialized
  fields and `[Range]` / `[Header]` attributes for C#.
