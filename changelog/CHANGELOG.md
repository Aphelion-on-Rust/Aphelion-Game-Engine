# Changelog

## How deliveries are named

Every zip is called `aphelion-engine-v0.<minor>.<patch>-alpha`. The first one is `v0.1.0-alpha`, the next
`v0.1.1-alpha`, and so on up to `v0.1.12-alpha`. After that the middle number goes up by one and the last
one starts again: `v0.2.0-alpha`, `v0.2.1-alpha` ... `v0.2.12-alpha`, then `v0.3.0-alpha`.
The version in the root `Cargo.toml` is the version of the latest delivery.

## How to read this file

Every change is written as a ticket you can copy into GitHub:

- **[PR]**: a feature or step, with what changed, the tests, the docs and the known issues.
- **[BUG]**: a bug that was found and fixed.
- **[REFACTOR]**: a change to how the code is organised, with the behaviour staying the same.

Newest first. Add the next delivery above this one, as a new `## v0.x.y-alpha` section.

**Status of everything below:** the code was written without a Rust compiler, so nothing has been compiled
or run yet. The tests are written, not run. The first `cargo check` and `cargo test` will find some errors.

---

## v0.1.10-alpha (2026-11-21)

Step 9a: the Rust side of scripting. What scripts can do, how they are run (including collision and trigger events), a Rust script host, and the Console.

### Ticket index

- [PR] Step 9a: Script API, session and Console
- [REFACTOR] The script host gets the API, and the runner uses the session

### Tickets

#### [PR] Step 9a: Script API, session and Console
- **Labels:** `feature`, `engine`, `editor`
- **Date:** 2026-11-21
- **Description:** Everything scripts need on the Rust side, so the C# host (9b) only has to call C# methods and hand over the API.

**Changes**
- **engine:** `ScriptApi`: log, find / move / switch off / destroy objects, transform (local and world), time, keyboard and mouse, physics (velocity, impulse, raycast, walking a character, grounded) and the fields of a script. Everything that changes something says whether it worked.
- **engine:** `GameWorld`, the real API over the scene, the physics world, the input and the log. A script that moves an object also moves its physics body.
- **engine:** `ScriptSession` runs the lifecycle for any host (sync, FixedUpdate, mouse events, Update, OnIK, LateUpdate, OnPreRender, broadcast, shutdown) and `deliver_physics` sends OnCollisionEnter / Exit / Stay and OnTriggerEnter / Exit / Stay to the scripts of both objects, with the other object.
- **engine:** `NativeHost`: scripts written as Rust functions, registered per script asset.
- **engine:** the physics world gets `teleport` (move a body, 2D bodies and characters too) and `step_report` (the events plus everything touching or inside a trigger).
- **editor:** Play mode runs the scripts: FixedUpdate before each physics step, collision events after it, Update, LateUpdate and OnPreRender once per frame, and OnApplicationQuit / OnDisable / OnDestroy when you stop. Scripts see the same keys and mouse as the editor.
- **editor:** the **Console** panel (it was a placeholder) shows the log with colors, counts and a Clear button, and keeps the last 1000 lines. If the scene has scripts but no host, Play adds a warning.

**Tests**
- **engine:** lifecycle order and logging, moving an object, reading keys and time, finding and switching off other objects, reading and changing script fields, collisions reaching both objects with the other one, a script move reaching the physics body, physics calls without physics and scripts without a handler, a step report, teleporting bodies and characters.
- **editor:** scripts run in Play mode and get their end events on Stop, a script move is undone by Stop, the Console adds lines with the name of the object, drops the oldest, and clears.

**Docs**
- `docs/SCRIPTING.md` (new), `docs/LIFECYCLE.md`, `docs/PLAY_MODE.md`, `docs/EDITOR_UI.md`.

**Known issues**
- There is no C# yet: nothing runs the scripts of a project until 9b. Scripts written in Rust can be registered in code only.
- OnMouse events need an object under the cursor, and nothing sets that in Play mode yet.
- Scripts can't create objects or place prefabs yet.
- Script fields can be read and changed, but the C# attributes ([Range] ...) come with the C# host.
- The Console shows the object's name from when the line was added, and does not jump to the object when clicked.

#### [REFACTOR] The script host gets the API, and the runner uses the session
- **Labels:** `refactor`, `engine`
- **Done in:** Step 9a (Script API, session and Console)
- **Description:** `ScriptHost::invoke` now also gets `&mut dyn ScriptApi`, so a host can do things in the game. The frame-by-frame logic that lived inside `ScriptRunner` moved into `ScriptSession`, which owns no scene and gets a `GameWorld` per call. `ScriptRunner` keeps its public methods and uses a session, and the editor uses a session directly.

---

## v0.1.9-alpha (2026-11-21)

Step 8g: 2D physics. Colliders, bodies and joints for 2D objects, which live in the XY plane.

### Ticket index

- [PR] Step 8g: 2D physics
- [REFACTOR] 2D bodies are 3D bodies kept in a plane

### Tickets

#### [PR] Step 8g: 2D physics
- **Labels:** `feature`, `engine`, `grp`, `editor`
- **Date:** 2026-11-21
- **Description:** `Collider2D`, `Body2D` and `Joint2D` components, simulated by the same physics world as the 3D ones, with the outlines of selected 2D colliders in the Scene view and three new Create menu objects.

**Changes**
- **engine:** `Collider2D` (Box, Circle, Capsule, with offset, trigger, friction and bounciness), `Body2D` (Dynamic, Kinematic or Static, mass, gravity scale, damping, freeze rotation) and `Joint2D` (Fixed, Hinge, Slider, Spring). They are in the Add Component list and have Inspector fields that show only what the chosen shape or kind uses.
- **engine:** `extract_colliders_2d` turns the 2D colliders of a scene into flat shapes in the XY plane (a box is a deep box, a circle a ball, a capsule a capsule), and `extract_colliders` ignores them (and the other way round).
- **engine:** 2D objects keep to the plane: `BodyParams::plane`, no moving along Z, no turning around X or Y. The Z of a 2D object does not matter for what it hits and is given back when positions are read, so a ball at Z = 5 lands on a floor at Z = 0.
- **engine:** `from_scene` builds 2D objects (a Collider2D without a Body2D never moves) and 2D joints (a hinge turns around Z, a slider moves along its axis).
- **engine:** three Create menu objects: Physics 2D Box, Physics 2D Circle and Floor 2D.
- **grp:** `collider2d_lines` draws the outline of the 2D colliders of the selected objects, flat at the object's Z.
- **editor:** the Scene view shows those outlines, and Play mode runs 2D objects like the others.

**Tests**
- **engine:** a 2D box and circle land and rest on a 2D floor, the Z of a 2D object is ignored and given back, a tilted 2D box falls over and lies flat, frozen rotation never turns, a 2D hinge makes a pendulum in the plane, a planar body in a 3D world never leaves its plane; 2D extraction of each shape (and 3D extraction ignoring 2D); the 2D presets.
- **grp:** the number of outline lines of each 2D shape, flat at the Z of the object, and a box outlined as a rectangle.
- **editor:** a 2D box falls in Play mode, keeps its Z and stays in the plane.

**Docs**
- `docs/PHYSICS.md` (2D physics), `docs/PLAY_MODE.md`, `docs/EDITOR_UI.md`.

**Known issues**
- No polygon collider yet, only boxes, circles and capsules.
- No 2D character controller. The character controller is 3D, and WASD in Play mode only drives 3D characters.
- The Physics 2D Circle preset shows a square sprite until there is a circle picture.
- 2D and 3D objects are not meant to touch each other.
- Wheels and mesh and terrain colliders are still to do (they need meshes and terrain).

#### [REFACTOR] 2D bodies are 3D bodies kept in a plane
- **Labels:** `refactor`, `engine`
- **Done in:** Step 8g (2D physics)
- **Description:** There is no second physics engine. A 2D body is a body of the same world with a `plane` set: after every integration and every contact pass, its Z speed and its turning around X and Y are removed and its Z is put back to 0, and its inertia only allows turning around Z. Collisions, friction, bounce, joints and events are shared with 3D.

---

## v0.1.8-alpha (2026-11-20)

Step 8f: the character controller. A capsule that walks, slides along walls, climbs steps, follows slopes and jumps, and WASD and Space to try it in Play mode.

### Ticket index

- [PR] Step 8f: Character controller
- [REFACTOR] Play mode passes the keys to the physics world

### Tickets

#### [PR] Step 8f: Character controller
- **Labels:** `feature`, `engine`, `grp`, `editor`
- **Date:** 2026-11-20
- **Description:** A CharacterBody component makes an object a walking character, moved by a wanted speed and a jump request, and the editor lets you walk it around in Play mode.

**Changes**
- **engine:** `CharacterBody` component: height, radius, center, step height and the steepest slope it can stand on. It is in the Add Component list, has Inspector fields, and **+ Create > Character** makes a ready-made one.
- **engine:** `CharacterController`: walks sideways and is pushed out of what it hits (so it slides along walls), climbs ledges up to the step height, falls with gravity, jumps, is stopped by ground and ceilings, follows the ground down slopes and steps, and tells if it stands on ground that is not too steep (steeper ground makes it slide). Triggers and its own colliders are never in its way.
- **engine:** characters in the physics world (`add_character`, `set_character_input`, `characters`, `character_grounded`). A character is a kinematic capsule to everything else, so dynamic bodies can't go through it. `from_scene` builds characters from the component and ignores the object's own Body3D and colliders.
- **grp:** `character_lines` draws the capsule of the selected characters (light blue), shown in the Scene view.
- **editor:** in Play mode W A S D or the arrow keys walk every character along X and Z (4 m/s, diagonals not faster), Space jumps. It is ignored while you type in a text box.

**Tests**
- **engine:** falling, landing and standing, walking at the wanted speed, stopping at a wall and sliding along it, climbing a low ledge and not a high one, walking down a small step, a jump (height, landing, a jump in the air ignored), a ceiling stopping a jump, gentle and steep slopes, triggers and its own collider ignored, the capsule collider. In the world: landing, walking, jumping, a ball stopped by a character, standing on a box, and a character built from a scene.
- **grp:** the capsule outline of a selected character.
- **editor:** the keys walk and jump a character and its position is written into the scene, and diagonals are not faster.

**Docs**
- `docs/PHYSICS.md` (characters), `docs/PLAY_MODE.md`, `docs/EDITOR_UI.md`.

**Known issues**
- The capsule always stands up straight, and the character does not turn by itself (turning it is up to game code or scripts).
- It does not ride on moving platforms, and it does not push boxes.
- On ground that is too steep it slides slowly down instead of at the speed gravity would give.
- A very thin wall (thinner than a few millimeters) can still be missed at high speed.
- The keys walk along the world axes, not along where the camera looks, until scripts take over.

#### [REFACTOR] Play mode passes the keys to the physics world
- **Labels:** `refactor`, `editor`
- **Done in:** Step 8f (Character controller)
- **Description:** `PlayController::advance` now takes a `PlayInput` (the keys as a walking direction and a jump). The app reads the keys and gives them to the controller, which tells every character in the world. The physics world and the play controller never read the keyboard themselves.

---

## v0.1.7-alpha (2026-11-20)

Step 8e: joints. Fixed, ball, hinge, slider and spring joints between two objects or between an object and the world.

### Ticket index

- [PR] Step 8e: Joints
- [REFACTOR] A joint to the world is a joint to a hidden static body

### Tickets

#### [PR] Step 8e: Joints
- **Labels:** `feature`, `engine`, `grp`
- **Date:** 2026-11-20
- **Description:** A Joint3D component holds its object to another object or to a point in the world, and the physics world keeps them together.

**Changes**
- **engine:** `Joint3D` component: kind (Fixed, Ball, Hinge, Slider, Spring), the connected object (empty = a point in the world), anchors, axis, optional limits (degrees for a hinge, meters for a slider), spring stiffness, damping and rest length, and `collide_connected`.
- **engine:** the component is in the Add Component list and has Inspector fields that show only what its kind uses. A new field helper for references to other objects (the Inspector already had the object picker).
- **engine:** `PhysicsWorld::add_joint` and `JointParams`. `from_scene` builds the joints of the scene, turning hinge limits from degrees into radians, and gives objects that only have a joint a (static) body.
- **engine:** Ball joints keep the anchor points together. Fixed joints also keep the turn. Hinges keep the anchors together and the axes lined up, with limits that only push back. Sliders keep the anchors on the axis, lock the turn, and have limits. Springs pull or push the anchors toward their rest length, with damping.
- **engine:** joined bodies do not collide with each other unless `collide_connected` is on.
- **grp:** `joint_lines` draws the joints of the selected objects (a cross at the anchor, a line to the other anchor, the axis of a hinge or slider) and the editor shows them in the Scene view.

**Tests**
- **engine:** a ball joint makes a pendulum that keeps its length and swings down, a hinge keeps a body in its plane even when pushed along the axis, hinge limits stop the swing, a fixed joint holds a body in the air, two bodies with a fixed joint move as one, a slider only moves along its axis and stops at its limit, a spring settles where its pull balances the weight, joined bodies don't collide unless asked (and a spring without strength does nothing), joints need bodies that exist, and a joint in a scene hangs a cube from a point in the world.
- **grp:** the lines of each kind of joint (cross, line, axis), and that only selected objects get joint lines.

**Docs**
- `docs/PHYSICS.md` (joints), `docs/EDITOR_UI.md`.

**Known issues**
- Joints can't break (no break force) and have no motors.
- Joint anchors and axes ignore the scale of the objects.
- A joint under a very heavy load stretches a bit before it pulls back, and a very stiff spring on a very light body can overshoot.
- The limits of a hinge are measured from how it was placed when Play started, there is no way to set the zero angle yet.
- A chain of many joined bodies needs more `iterations` to stay tight.

#### [REFACTOR] A joint to the world is a joint to a hidden static body
- **Labels:** `refactor`, `engine`
- **Done in:** Step 8e (Joints)
- **Description:** A joint that holds on to a point in the world gets a hidden static body at the origin, not turned, so its anchor on that side is simply a world point. Every joint then has a body on both sides and the solver has no special case. The hidden body never moves and is not listed in `positions()` or `poses()`.

---

## v0.1.6-alpha (2026-11-20)

Step 8d: bodies turn. Boxes tip over and settle flat, balls roll, and a hit away from the middle makes things spin.

### Ticket index

- [PR] Step 8d: Turning bodies and contact points
- [REFACTOR] The physics world keeps each collider's place inside its body

### Tickets

#### [PR] Step 8d: Turning bodies and contact points
- **Labels:** `feature`, `engine`, `editor`
- **Date:** 2026-11-20
- **Description:** Dynamic bodies get a rotation, an angular velocity and an inertia, and every touching pair gets several contact points, so pushes can turn bodies.

**Changes**
- **engine:** bodies turn: rotation, angular velocity (`rotation`, `angular_velocity`, `set_angular_velocity`, `poses`), angular damping, and `lock_rotation` (a body that can't turn). The Body3D fields `angular_damping` and `lock_rotation` are now used.
- **engine:** inertia from the solid colliders of a body: the mass is shared by volume, and each shape's own inertia plus the parallel axis rule for shapes away from the center. A capsule and a prism are treated as cylinders.
- **engine:** `manifold` module: up to 8 contact points per touching pair, found from farthest points in directions leaning away from the push direction (a box face gives its four corners, an edge gives two points, a ball gives one).
- **engine:** the contact solver works at each contact point: normal impulse, bounce and friction now include the turning, with impulses added up over the iterations so they never pull bodies together.
- **engine:** a body's colliders keep their place inside the body, so raycasts, trigger checks and collisions use the real turned position.
- **editor:** in Play mode the rotation is written into the Transform (Euler angles in degrees, inside the parent).

**Tests**
- **engine:** inertia of a cube and a ball and of colliders far from the center, a tilted box falls over and lies flat, a sliding ball starts to roll, a hit above the middle makes a box spin, locked rotation, a body spinning by its angular velocity, static bodies don't turn and the poses list, raycasts against a turned body.
- **engine:** contact points: a box on the floor (four corners, either shape first), a box on its edge (two points), a ball (one point), every pair of the five shapes.
- **editor:** a tilted cube falls over in the scene and its rotation is written into the Transform.

**Docs**
- `docs/PHYSICS.md` (turning, inertia, contact points, limits), `docs/PLAY_MODE.md`.

**Known issues**
- The origin of an object is treated as its center of mass, so a body with colliders off to one side does not balance on its true center.
- No sleeping: a resting stack stays still but is still calculated every step. A tall stack of boxes may slowly wobble.
- No gyroscopic effects (a fast spinning body does not wobble) and no continuous collision for very fast bodies.
- A capsule and a prism use the inertia of a cylinder, which is close but not exact.
- Kinematic bodies can't be turned by the physics, and `set_angular_velocity` does nothing for them.

#### [REFACTOR] The physics world keeps each collider's place inside its body
- **Labels:** `refactor`, `engine`
- **Done in:** Step 8d (Turning bodies and contact points)
- **Description:** A body used to remember where its colliders were as a fixed offset in the world. Now each collider keeps its offset and turn inside the body, and its place in the world is worked out from the body's current position and rotation. `add_body` takes the body's rotation, and `Convex` can be turned (`with_rotation`).

---

## v0.1.5-alpha (2026-11-20)

Step 8c: Play mode. Press Play and the physics runs on your scene, press Stop and everything is put back.

### Ticket index

- [PR] Step 8c: Play mode
- [REFACTOR] The command layer asks the app for play actions instead of doing them

### Tickets

#### [PR] Step 8c: Play mode
- **Labels:** `feature`, `editor`
- **Date:** 2026-11-20
- **Description:** A toolbar with Play, Pause and Stop. While playing, the editor runs the physics world on a copy of the scene and writes the moving positions into the Transforms; Stop restores the scene exactly.

**Changes**
- **editor:** `play` module: the state (stopped, playing, paused), the saved copy of the scene, the clock; start, pause, stop and advance.
- **editor:** the game moves forward in fixed steps of 1/60 s whatever the speed of the screen, and a very long frame is cut short (at most 5 steps) so the editor never freezes.
- **editor:** positions of the bodies are written back into the Transforms, converted to positions inside the parent, so objects under a moved parent work.
- **editor:** toolbar under the menu bar: Play / Stop, Pause / Resume, the time played and the last thing that happened between two objects. Ctrl+P (the `scene.play` shortcut) toggles Play and Stop.
- **editor:** while playing, everything that would change the scene for good is refused with a message (edits, dragging numbers, prefab actions, saving, undo and redo). Selecting, the Scene view camera and panels still work.
- **editor:** the window title shows `[playing]`, and the unsaved-changes mark and the close question look at the scene Stop will bring back.

**Tests**
- **editor:** the cube falls and rests on the floor in the scene and Stop restores the scene exactly, pause and resume, a very long frame is cut short, nothing moves unless playing, a child of a moved parent keeps its place inside the parent, events are described with object names.
- **editor:** the play commands become requests, the shortcut maps to Play, and while playing edits, saving and undo are refused but selecting and the camera still work and everything works again after Stop.

**Docs**
- `docs/PLAY_MODE.md` (new), `docs/PHYSICS.md`, `docs/EDITOR_UI.md`.

**Known issues**
- Trigger and collision events are only shown in the toolbar, they are not sent to scripts yet (the scripting host comes later).
- Scene edits are refused while playing, there is no "keep the changes" option like some editors have.
- The scene is copied once when Play is pressed, so a very big scene may take a moment to start.
- Bodies do not turn yet, so objects slide and stack but do not tumble.
- There is no Game view only mode and no speed control (slow motion) yet.
- Play uses the software renderer, so it is smooth in release mode (`cargo run --release -p flux-editor`) and may be slow in debug mode.

#### [REFACTOR] The command layer asks the app for play actions instead of doing them
- **Labels:** `refactor`, `editor`
- **Done in:** Step 8c (Play mode)
- **Description:** Starting a game needs the physics world, which is not saved data and lives in the app. So the Play, Pause and Stop commands only put a `PlayRequest` in `ControllerState`, and the app does it after the frame's commands (the same way prefab and asset actions use `IoRequest`).

---

## v0.1.4-alpha (2026-11-19)

Step 8b: bodies move and collide. Gravity, damping, friction, bounce, triggers and events, for all five collider shapes.

### Ticket index

- [PR] Step 8b: The physics world
- [REFACTOR] Colliders are tested through one support function, not one test per pair of shapes

### Tickets

#### [PR] Step 8b: The physics world
- **Labels:** `feature`, `engine`
- **Date:** 2026-11-19
- **Description:** `PhysicsWorld` simulates the bodies and colliders of a scene: things fall, land, bounce, slide, stack and report when they touch or enter a trigger.

**Changes**
- **engine:** `PhysicsWorld::from_scene` builds a world from the active objects with a Body3D or a collider (a collider without a body is static), `add_body` builds one by hand, `step(dt)` moves time forward.
- **engine:** Dynamic bodies fall with gravity (default 0, -9.81, 0), slow down by their damping and are pushed out of what they hit (the lighter one more). Kinematic bodies move only with the velocity they are given, and carry what stands on them. Static bodies never move.
- **engine:** bounce (the bigger of the two colliders), friction (the square root of the two, limited by how hard they are pressed together), and no bounce for slow touches so resting things stay still.
- **engine:** triggers are not solid. `TriggerEnter` / `TriggerExit` and `CollisionEnter` / `CollisionExit` events, in the same order every time.
- **engine:** `set_velocity`, `add_impulse`, `body_position`, `velocity`, `positions` (the bodies that can move), `colliders` and `raycast` on the world as it is now.
- **engine:** collisions between any two of Box, Sphere, Capsule, Cylinder and Prism, found with GJK and EPA.

**Tests**
- **engine:** falling, gravity scale and damping, landing and resting on a floor, a bouncing ball, a kinematic platform that carries a crate, a static body that is not moved by a heavy one, a head-on collision of equal balls, heavy and light bodies, friction stopping a sliding box (and no friction not stopping it), a stack of two boxes, every shape resting on the floor, a trigger with its enter and exit events, collision events, impulses and unknown bodies, a world built from the physics presets, raycasts against a moving world.
- **engine:** the collision test: overlapping balls, boxes, a capsule on a box, a ball on a box, every pair of the five shapes (overlapping and apart), shapes exactly on top of each other, support points of a turned box.

**Docs**
- `docs/PHYSICS.md` (simulation, limits and how the collision test works).

**Known issues**
- Bodies move but do not turn yet (`lock_rotation` is always on). Rotation, with inertia and contact points, is planned for a later physics step.
- The world is not connected to the editor yet: there is no Play button and nothing is moved in the scene. That is step 8c.
- No sleeping, and very fast bodies can pass through thin colliders.
- Every pair of bodies is tested, so big scenes will need a faster broad phase.
- Events carry the two objects but not yet the contact point or the strength of the hit.
- `lock_rotation`, and `Body3D` fields beyond kind, mass, gravity scale and damping, are stored but not used yet.

#### [REFACTOR] Colliders are tested through one support function, not one test per pair of shapes
- **Labels:** `refactor`, `engine`
- **Done in:** Step 8b (The physics world)
- **Description:** Every collider is turned into a `Convex` that only answers "which of your points is farthest in this direction?". GJK and EPA work on that, so the five shapes need 5 small functions instead of 15 pair tests, and a new shape only needs its own support function.

---

## v0.1.3-alpha (2026-11-18)

Step 8a: the base of physics. Colliders, bodies (data only), raycasts, and collider outlines in the Scene view.

### Ticket index

- [PR] Step 8a: Colliders, bodies and raycasts
- [REFACTOR] World matrices moved from grp to the engine
- [REFACTOR] The draw list can carry lines

### Tickets

#### [PR] Step 8a: Colliders, bodies and raycasts
- **Labels:** `feature`, `engine`, `grp`, `editor`
- **Date:** 2026-11-18
- **Description:** Objects can be solid (Collider3D) and get a physical Body3D, rays can be shot at the colliders, and the editor shows the outline of the selected colliders.

**Changes**
- **engine:** `Collider3D` component with the shapes Box, Sphere, Capsule, Cylinder and Prism (3 to 32 sides), a center, trigger, friction and bounciness.
- **engine:** `Body3D` component: Dynamic, Kinematic or Static, mass, gravity scale, damping and lock rotation. It only stores the values for now.
- **engine:** both components are in the Add Component list, have Inspector fields that show only what the chosen shape or kind uses, can be reset and removed like the others.
- **engine:** three new Create menu objects: Physics Cube, Physics Sphere and Floor.
- **engine:** `physics` module: `extract_colliders` (every collider of the active objects with its world position, rotation and scaled size) and `raycast` (the first collider a ray hits, with distance, point and normal; triggers can be included or skipped; a ray that starts inside a shape does not hit it).
- **grp:** `gizmos::collider_lines` turns a collider into outline lines.
- **editor:** selecting an object with a collider shows its outline in the Scene view, green for solid and cyan for a trigger.

**Build**
- **engine:** now depends on `glam` (the physics maths and the world matrices).
- The project version is now 0.1.3-alpha.

**Tests**
- **engine:** raycasts for every shape (front, top, miss, from inside, maximum distance, nearest wins, triggers, a turned box), colliders in the world (scale rules per shape, turned center, inactive and zero-scale objects), the physics presets, world matrices.
- **grp:** outline line counts per shape, outline size and position, outlines of round shapes stay on their surface, turning and color, drawing lines (across the picture, behind the camera, crossing the near plane).

**Docs**
- `docs/PHYSICS.md` (new), `docs/RENDERING.md`, `docs/EDITOR_UI.md`.

**Known issues**
- Nothing moves yet: bodies do not fall and colliders do not collide. That is step 8b.
- No mesh collider, terrain collider or wheel collider yet, and no 2D physics (planned for later steps).
- Collider outlines are drawn on top of everything, they are not hidden by objects in front of them.
- Raycast tests every collider, with no speed-up structure yet.

#### [REFACTOR] World matrices moved from grp to the engine
- **Labels:** `refactor`, `engine`, `grp`
- **Done in:** Step 8a (Colliders, bodies and raycasts)
- **Description:** `local_matrix` and `world_matrix` now live in `flux_engine::scene::transform` because physics needs them too. `flux-grp` re-exports them under the same names, so the renderer and the editor did not change.

#### [REFACTOR] The draw list can carry lines
- **Labels:** `refactor`, `grp`
- **Done in:** Step 8a (Colliders, bodies and raycasts)
- **Description:** `RenderFrame` gained a `lines` list next to `selected` and `textures`. The software renderer draws them last, on top, with the part behind the camera cut off.

---

## v0.1.2-alpha (2026-11-17)

Step 7d: pictures. Asset files with fixed uuids, textured sprites and meshes, and a picker in the Inspector.

### Ticket index

- [PR] Step 7d: Textures and sprite images
- [REFACTOR] The built-in shapes carry texture coordinates
- [REFACTOR] The draw list carries the loaded textures

### Tickets

#### [PR] Step 7d: Textures and sprite images
- **Labels:** `feature`, `engine`, `grp`, `editor`
- **Date:** 2026-11-17
- **Description:** Pictures in the project's Assets folder become assets with a fixed uuid, and sprites and meshes can show them.

**Changes**
- **engine:** `assets` module: asset kinds (Texture for png, jpg, jpeg), the `.meta.yaml` file with the asset's uuid and texture filter (Smooth or Hard pixels), the asset library (model, controller, query).
- **editor:** scanning the Assets folder: a meta file with a new uuid is written the first time a picture is seen, the uuid never changes after that, and a picture copied together with its meta file gets a new uuid and a warning. A meta file that can't be read is a warning and the picture is left out.
- **editor:** the Project panel lists the pictures, has a Refresh button, and a Smooth / Hard pixels choice for each (written to the meta file).
- **engine:** `MeshDraw` gets Texture, Tiling and Offset, `SpriteDraw` gets a Sprite texture. Scenes saved before this still load (the new fields have defaults).
- **engine:** a new field kind, `AssetRef`, for fields that point to an asset file, and an asset picker widget in the Inspector.
- **grp:** texture sampling (smooth or hard pixels, repeating outside 0 to 1) and textured meshes and sprites. The color is multiplied with the picture, sprites use its alpha, sprites can flip left / right and up / down.
- **editor:** the Scene and Game views read the pictures they need (again when the file, its path or its filter changes).

**Build**
- **editor:** depends on the `image` crate (png and jpeg only) to read pictures.
- The project version is now 0.1.2-alpha.

**Tests**
- **engine:** asset kinds by extension, the library, the filter, the meta file (including an old one without a filter), asset reference rules, a mesh with a texture through YAML, an old mesh without texture fields.
- **grp:** sampling (hard pixels with the right orientation, repeating, smooth blending, broken pictures), textured sprites (each corner, flipped, see-through texel), textured meshes (multiplied with color, missing texture ignored), texture info in the draw list, texture coordinates of every shape.
- **editor:** scanning (meta files only for pictures, stable uuids, copied files, broken meta, filter, decoding), asset flows (refresh, filter saved and reloaded, unknown asset), assets found when a project opens, the commands.

**Docs**
- `docs/ASSETS.md` (new), `docs/RENDERING.md`, `docs/INSPECTOR.md`, `docs/EDITOR_UI.md`, `docs/PROJECT_FORMAT.md`.

**Known issues**
- Only pictures are assets so far. Meshes, audio and the rest come with the asset pipeline (step 10).
- Materials (shaders, normal maps) are not here, they come with the shader steps. For now a mesh has a color and a texture.
- There is no picture preview and no drag and drop of pictures into the editor yet. Put files in the Assets folder and press Refresh.
- Meshes ignore the alpha of a texture, only sprites use it.
- Changing a picture on disk shows after the next change in the view (the view does not watch the folder).
- Textures are not shared between the Scene and Game views, each reads its own copy.

#### [REFACTOR] The built-in shapes carry texture coordinates
- **Labels:** `refactor`, `grp`
- **Done in:** Step 7d (Textures and sprite images)
- **Description:** Every shape mesh (cube, sphere, plane, cylinder, capsule) gets a texture coordinate for each point, and the rasterizer interpolates it with perspective correction like the normals.

#### [REFACTOR] The draw list carries the loaded textures
- **Labels:** `refactor`, `grp`
- **Done in:** Step 7d (Textures and sprite images)
- **Description:** `RenderFrame` gained a `textures` map (asset uuid to picture) next to `selected`. `collect` leaves it empty and the editor fills it in, so the renderer never touches the disk.

---

## v0.1.1-alpha (2026-11-15)

Step 7c: look around the Scene view, click to select, and see what is selected.

### Ticket index

- [PR] Step 7c: Scene view camera, picking and selection highlight
- [REFACTOR] The draw list carries the selected objects
- [REFACTOR] The viewport cache also watches the camera and the selection

### Tickets

#### [PR] Step 7c: Scene view camera, picking and selection highlight
- **Labels:** `feature`, `grp`, `editor`
- **Date:** 2026-11-15
- **Description:** The Scene view gets its own orbit camera, a click selects the object under the mouse, and the selection is drawn highlighted.

**Changes**
- **grp:** `OrbitCamera`: a camera that circles a target point (yaw, pitch, distance) with orbit, pan, zoom and focus.
- **grp:** `pick`: the nearest mesh or sprite under a point of the picture, by sending a ray through it. Works for perspective and orthographic cameras.
- **grp:** the software renderer draws selected meshes and sprites mixed 35% toward orange.
- **editor:** the Scene view is interactive: right-drag orbits, middle-drag pans, the wheel zooms, a click selects (Ctrl+click adds, a click on nothing clears), F focuses on the selected object.
- **editor:** `scene_view` model, controller and query for the Scene view camera (so the camera has one owner), and new commands `SceneViewOrbit`, `SceneViewPan`, `SceneViewZoom`, `SceneViewFocus`, `SceneViewReset`, `PickAt`.
- **editor:** selecting in the Scene view also opens the object's parents in the Hierarchy.

**Build**
- **grp:** re-exports `glam`, so the editor uses the same version.
- The project version is now 0.1.1-alpha.

**Tests**
- **grp:** the orbit camera (directions, always looking at the middle, orbit direction, pitch limit, pan, zoom limits, focus), picking (middle hit, empty corner, nearest wins, scaled and moved objects, sprites, mesh in front of a sprite, behind the camera, orthographic), the orange highlight.
- **editor:** the camera model, focus, command flows for moving the camera, focusing, clicking an object, Ctrl+click and clicking on nothing, and the F shortcut.

**Docs**
- `docs/RENDERING.md` (picking, the orbit camera, Scene view controls) and `docs/EDITOR_UI.md`.

**Known issues**
- The Scene view camera is not saved with the project.
- Picking tests every triangle of every object, which is fine for small scenes and will need a speed-up (bounding boxes) for big ones.
- Selected objects are tinted, there is no outline or move / rotate / scale handles yet.
- Sprite images, textures and materials come in the next step (7d).

#### [REFACTOR] The draw list carries the selected objects
- **Labels:** `refactor`, `grp`
- **Done in:** Step 7c (Scene view camera, picking and selection highlight)
- **Description:** `RenderFrame` gained a `selected` list so a renderer can highlight the selection without knowing about the editor. `collect` leaves it empty and the editor fills it in.

#### [REFACTOR] The viewport cache also watches the camera and the selection
- **Labels:** `refactor`, `editor`
- **Done in:** Step 7c (Scene view camera, picking and selection highlight)
- **Description:** The Scene and Game view cache now remembers the camera and the selection it was drawn with, and the Scene view is drawn again when either changes. The Game view ignores both.

---

## v0.1.0-alpha (2026-11-15)

The first delivery: everything built so far, steps 1 to 7b.

### Ticket index

- [PR] Step 7b: Software renderer and Scene / Game views
- [PR] Step 7a: Render components and the draw list
- [REFACTOR] The descriptions of the built-in components are now one table per component
- [REFACTOR] Resetting a component calls `ComponentData::reset` instead of listing the kinds
- [REFACTOR] The Inspector takes the component name from `type_name`
- [PR] Step 6b: Eclipse Inspector UI
- [BUG] Editing a field that a struct gained in its schema was refused
- [REFACTOR] Number boxes edit a `NumberTarget` made of object, component, field path and part (X / Y...
- [REFACTOR] Number drags go through the same rules as every other change (`set_field`)
- [PR] Step 6a: Field descriptions, attributes and script fields (Eclipse Inspector, part 1)
- [REFACTOR] `ScriptData::new(script, enabled)` instead of writing the struct out
- [PR] Step 4d: Editor polish
- [BUG] Inspector used a Vec3 to [f32; 3] conversion that did not exist (would not compile)
- [PR] Step 5c: Aphelion's Control and prefab saving
- [REFACTOR] The date helpers moved from the launcher to `flux-core` (`flux_core::clock`)
- [REFACTOR] `project_io` reads scenes and prefabs with one shared folder-listing function
- [REFACTOR] `PrefabData` can be compared (`PartialEq`)
- [PR] Step 5b: Undo / redo history
- [REFACTOR] `apply_all` records the history around every command that edits the scene
- [REFACTOR] The default layout has seven panels (History added)
- [PR] Step 5a: Projects
- [REFACTOR] The editor starts with a demo scene only when no project is given
- [REFACTOR] `SceneData` can be compared (`PartialEq`), used for the unsaved-changes marker
- [PR] Step 4c: Launcher and shared core
- [REFACTOR] New crate `flux-core` holding the MIVC base, errors and YAML storage, moved out of the...
- [REFACTOR] Re-exports `flux_core::{error, mivc, storage}`, so existing paths such as...
- [REFACTOR] `ReadOnly` for views now accepts up to four models
- [REFACTOR] The settings store moved to `flux-core` (same folder as before)
- [PR] Step 4b: Editor window and drawing
- [PR] Step 4a: Editor logic
- [REFACTOR] `View` now takes a bundle of read-only models (`type Models<'a> = (&'a A, &'a B)`) and a...
- [PR] Step 3b: Script lifecycle events
- [PR] Step 3: Game loop, time, input, GC
- [REFACTOR] `Vec2` derives `Default` in `math` instead of an impl in the input module
- [PR] Step 2: Scene core
- [PR] Step 1: Foundation

### Tickets

#### [PR] Step 7b: Software renderer and Scene / Game views
- **Labels:** `feature`, `grp`, `editor`
- **Date:** 2026-11-14
- **Description:** A CPU software renderer and the real Scene and Game views.

**Changes**
- **grp:** `software` module: a renderer that draws a `RenderFrame` on the CPU into an image (red, green, blue, alpha bytes).
- **grp:** meshes are drawn with near-plane clipping, a depth buffer, perspective-correct colors and normals, and faces that point away from the camera are skipped.
- **grp:** lighting: ambient light plus directional, point (smooth falloff to its range) and spot (cone) lights. Unlit meshes show their color as it is. No shadows yet.
- **grp:** sprites are drawn after the meshes in order (a higher order on top), flat colored, and hidden by meshes in front of them.
- **grp:** the built-in shapes as triangle meshes: Cube, Sphere, Plane, Cylinder, Capsule.
- **grp:** `RenderBackend` trait, so the GPU renderer (step 7d) can replace the software one.
- **editor:** the Scene and Game panels show the rendered picture. Game uses the scene's camera (a notice and a default view if there is none), Scene uses a built-in camera for now.
- **editor:** the picture is drawn again only when the scene or the panel size changes, and never wider than 640 pixels.
- **editor:** the demo scene has a real camera, a directional light, a ground, a crate and a ball.

**Build**
- **editor:** depends on `flux-grp`.

**Tests**
- **grp:** mesh sanity (valid triangles, unit normals, documented sizes), lighting (ambient, directional, point range and falloff, spot cone, light colors), and pictures: empty scene, cube in the middle, depth order in both drawing orders, lit and unlit colors, back faces, point light on the ground, near-plane clipping, every shape, sprite order and meshes in front, the backend trait.

**Docs**
- `docs/RENDERING.md`: the software renderer and the Scene / Game views.

**Known issues**
- No shadows yet (the shadow switches are stored for later), no gamma correction, sprites are flat colored (images come with the asset step).
- The Scene view has a fixed camera until step 7c (orbit, pan, zoom).
- Drawing on the CPU is slow in a debug build. Use `cargo run --release -p flux-editor`.
- The picture can only be checked by running the editor (the renderer itself is covered by tests).

#### [PR] Step 7a: Render components and the draw list
- **Labels:** `feature`, `engine`, `grp`, `editor`
- **Date:** 2026-11-12
- **Description:** The ViewCamera, LightSource, MeshDraw and SpriteDraw components, the Create menu, and the maths that turns a scene into a draw list.

**Changes**
- **engine:** four components that make things appear, with their own names: `ViewCamera`, `LightSource`, `MeshDraw` (built-in Cube, Sphere, Plane, Cylinder, Capsule) and `SpriteDraw`.
- **engine:** `ComponentData` gained the four kinds, plus `type_name`, `reset` and `new_of_kind`.
- **engine:** ready-made objects (`ObjectPreset`: Empty, Cube, Sphere, Plane, Cylinder, Capsule, Camera, Directional / Point / Spot Light, Sprite) and `SceneController::create_from_preset`.
- **grp:** `frame` module: world matrices from the parent chain, the game camera (highest priority, with a fallback camera), perspective and orthographic projection, and `collect`, which turns a scene into a `RenderFrame` of meshes, sprites (sorted by order) and lights. Left-handed, Y up, Z forward, Euler rotation in the order Z, X, Y. No GPU.
- **editor:** Hierarchy `+ Create` is a menu of the ready-made objects, the Inspector has `Add Component`, and every new component is edited like any other (the camera shows Field of View only for Perspective, a Directional light has no Range, only a Spot light has a Spot Angle).

**Build**
- **grp:** depends on `glam` for the matrix maths.

**Tests**
- **grp:** nested parent matrices, the rotation order, skipped inactive / invisible things, camera priority and ties, perspective and orthographic projection, light position and direction, sprite sorting and size, the fallback camera.
- **engine:** presets, addable kinds, reset, every described field readable and writable, enum options, show / hide rules of the camera.
- **editor:** create a preset, set a camera field (kept in range), reset, add a component, refuse an unknown one.

**Docs**
- `docs/RENDERING.md` (the plan for step 7 and the components), updates to `docs/INSPECTOR.md` and `docs/EDITOR_UI.md`.

**Known issues**
- Nothing is drawn yet. The Scene and Game panels stay placeholders until 7b.
- `Transform` and `RectTransform` keep their names. Say so if you want them renamed too.
- Meshes are the built-in shapes only, sprites are plain rectangles, there are no materials or textures yet.
- A RectTransform object is only moved by its position, UI drawing comes later.

#### [REFACTOR] The descriptions of the built-in components are now one table per component
- **Labels:** `refactor`, `engine`
- **Done in:** Step 7a (Render components and the draw list)
- **Description:** the descriptions of the built-in components are now one table per component. Every field is written once (name, kind, attributes, get, set) and the schema, reader and writer are made from it.

#### [REFACTOR] Resetting a component calls `ComponentData::reset` instead of listing the kinds
- **Labels:** `refactor`, `editor`
- **Done in:** Step 7a (Render components and the draw list)
- **Description:** resetting a component calls `ComponentData::reset` instead of listing the kinds.

#### [REFACTOR] The Inspector takes the component name from `type_name`
- **Labels:** `refactor`, `editor`
- **Done in:** Step 7a (Render components and the draw list)
- **Description:** the Inspector takes the component name from `type_name`.

#### [PR] Step 6b: Eclipse Inspector UI
- **Labels:** `feature`, `editor`, `engine`
- **Date:** 2026-11-11
- **Description:** The Eclipse Inspector draws every component from the description of its fields.

**Changes**
- **editor:** the Inspector now draws every component from the description of its fields instead of hard-coded rows. Transform, RectTransform and scripts all use the same drawing code.
- **editor:** a widget for every field kind: checkbox, slide-to-change number (or a slider with `[Range]`), text (several lines with `Multiline`), Vec2 / Vec3 number rows, color picker, enum drop-down, object picker, lists (add / remove elements) and structs (indented foldouts), nested to any depth.
- **editor:** attributes at work: headers, spaces, foldout groups, tooltips, labels, read-only (greyed out), hidden fields, `ShowIf` / `HideIf`, `Min` and `Range` limits in the number boxes.
- **editor:** right-click a field name for "Reset to default".
- **editor:** new commands `SetField`, `ResetField`, `ListPush`, `ListRemove`. Typing in a field is one undo step (steps for the same field merge), add / remove / reset are one step each.
- **engine:** `InspectController::get_field` and `inspect::query::read_field`.
- **editor:** `NumberFieldConfig::for_field`: the limits, whole-number counting and drag speed of a number box come from the field's kind and attributes (a range takes about 200 pixels to cross).

**Tests**
- **editor:** number target maths, number box settings from attributes, and the command flows on the demo script: range, wrong kind, typing merged into one step, lists, reset, a number drag inside a struct.
- **engine:** reading a field by path, a struct entry that did not exist yet.

**Docs**
- `docs/INSPECTOR.md` has an "In the editor" section, `docs/EDITOR_UI.md` is updated.

**Known issues**
- The drawing code can only be checked by running the editor (the Inspector against the demo Player script shows every kind of field).
- Object pickers list all objects of the scene by name, there is no search yet.
- Several objects selected at once are not edited together.
- Foldout open / closed state is remembered by the window, not saved.

#### [BUG] Editing a field that a struct gained in its schema was refused
- **Labels:** `bug`, `engine`
- **Found in:** Step 6b (Eclipse Inspector UI)
- **Description:** a struct that gains a field in its schema can now have that field set (it gets an entry when first edited). Before, editing it was refused.
- **Fixed by:** the PR of Step 6b

#### [REFACTOR] Number boxes edit a `NumberTarget` made of object, component, field path and part (X / Y...
- **Labels:** `refactor`, `editor`
- **Done in:** Step 6b (Eclipse Inspector UI)
- **Description:** number boxes edit a `NumberTarget` made of object, component, field path and part (X / Y / Z / whole) instead of a hard-coded list of Transform fields. The old `ComponentField` list and `read_field` / `write_field` helpers are gone.

#### [REFACTOR] Number drags go through the same rules as every other change (`set_field`)
- **Labels:** `refactor`, `editor`
- **Done in:** Step 6b (Eclipse Inspector UI)
- **Description:** number drags go through the same rules as every other change (`set_field`).

#### [PR] Step 6a: Field descriptions, attributes and script fields (Eclipse Inspector, part 1)
- **Labels:** `feature`, `engine`, `editor`, `core`
- **Date:** 2026-11-11
- **Description:** Field descriptions, attributes such as [Range], nested structs and lists, and script field values with their rules.

**Changes**
- **engine:** `inspect` module: a component describes its fields (kind, default, attributes) and the Inspector will draw from that. Kinds: Bool, Int, Float, Text, Vec2, Vec3, Color, Enum, ObjectRef, List and Struct (the `[Serializable]` class), nested to any depth.
- **engine:** attributes: Range, Min, Label, Tooltip, Header, Space, ReadOnly, Hide, Multiline, Group, ShowIf, HideIf.
- **engine:** the rules: the kind must fit, Range and Min keep values inside (ints are rounded), enum options are checked, read-only is respected everywhere inside, and a refused change leaves the scene unchanged.
- **engine:** `InspectController`: set a field, reset it to its default, add / remove list elements, and fill a script's missing fields with defaults. Works through paths into structs and lists.
- **engine:** script field values are stored on the Script component (`ScriptData::fields`).
- **engine:** Transform and RectTransform described with the same system, so anchors and pivot are kept between 0 and 1.
- **engine:** `layout` (headers, spaces, foldout groups, ShowIf / HideIf) and readable labels (`jumpHeight` -> "Jump Height") for the Inspector to use.
- **engine:** `Rgba` color.
- **editor:** script schemas are read from `Library/script_schemas` when a project opens, and scripts get default values for their fields. A schema that can't be read is a warning.
- **editor:** the demo scene's Player script has a demo schema with every kind of field.
- **core:** layout paths for the script schema files.

**Tests**
- **engine:** rules (clamp, kinds, enums, nested lists and structs, paths and read-only inheritance), defaults and syncing, reading / writing by path, the controller (range, refusals, nested values, lists, reset, syncing, built-in components, RectTransform anchors, missing schema), layout and visibility, built-in fields, and YAML round trips of a scene with script values and of a schema using every kind and attribute.
- **editor:** schemas loaded on open, defaults filled in, a broken schema file is a warning.

**Docs**
- `docs/INSPECTOR.md`: kinds, attributes, rules, the schema and value file formats.

**Known issues**
- The Inspector still draws Transform, RectTransform and Script the old way. Step 6b draws every component from the descriptions.
- The scripting host (step 9) will write the schema files. Until then they are written by hand.
- Fields added to a schema are filled in, but a struct that gains a field inside an existing value is not (it gets the new field when a new value is created).
- `ObjectRef` stores an object uuid. Picking an object comes with the Inspector UI.

#### [REFACTOR] `ScriptData::new(script, enabled)` instead of writing the struct out
- **Labels:** `refactor`, `engine`
- **Done in:** Step 6a (Field descriptions, attributes and script fields (Eclipse Inspector, part 1))
- **Description:** `ScriptData::new(script, enabled)` instead of writing the struct out.

#### [PR] Step 4d: Editor polish
- **Labels:** `feature`, `editor`
- **Date:** 2026-11-11
- **Description:** Editor polish: pointer wrap while dragging, rename in the Hierarchy, reset / remove components, and the unsaved-changes question.

**Changes**
- **editor:** the hidden pointer wraps around the window edges while a number is dragged, and the jump it causes is ignored, so a long drag never runs out of room.
- **editor:** rename in the Hierarchy: double-click, F2 or right-click > Rename. Enter or clicking away accepts, Escape cancels, an empty name changes nothing. One undo step, typing merges.
- **editor:** the Inspector can Reset a Transform / RectTransform to its defaults and Remove a component that is not a Transform. Both are undoable.
- **editor:** closing the editor with unsaved changes asks: Save and close / Close without saving / Cancel. If saving fails the editor stays open and the status bar says why.
- **editor:** the Inspector says when an object is a prefab instance.

**Tests**
- **editor:** pointer wrap and jump rules, rename flow (accept, cancel, empty, undo, F2), rename ends when the object disappears, reset / remove component flows.
- **engine:** vector conversion and axis setting.

**Docs**
- `docs/EDITOR_UI.md`: rename, reset / remove, pointer wrap, unsaved-changes question.

**Known issues**
- Components that don't exist yet have no Inspector fields, they arrive with their steps.
- The window-closing question and the pointer wrap can only be checked by running the editor.

#### [BUG] Inspector used a Vec3 to [f32; 3] conversion that did not exist (would not compile)
- **Labels:** `bug`, `engine`
- **Found in:** Step 4d (Editor polish)
- **Description:** `Vec3` converts into `[f32; 3]`. The Inspector had relied on that conversion since step 4b without it existing, which would not have compiled.
- **Fixed by:** the PR of Step 4d

#### [PR] Step 5c: Aphelion's Control and prefab saving
- **Labels:** `feature`, `engine`, `editor`, `core`
- **Date:** 2026-11-10
- **Description:** Aphelion's Control: prefab saves with a revision history, and reverting a single revision.

**Changes**
- **engine:** `control` module (Aphelion's Control): every prefab save is stored as a revision of changes (objects added / removed / renamed / switched / moved, components added / removed / edited), each with its old and new value.
- **engine:** reverting a revision undoes only that revision's changes. A change that later edits touched again is kept and reported. The first revision can't be reverted. A revert is saved as a new revision, history is never rewritten.
- **engine:** `PrefabController::update_from_instance` ("apply"): writes a scene instance back into its prefab, keeping the prefab's uuids and component ids for everything that lines up.
- **engine:** `SceneController::set_prefab_source`.
- **editor:** Create Prefab, Apply Changes to Prefab (Hierarchy right-click), Place in scene (Project panel), prefab files in `Assets/Prefabs`, a list of the project's prefabs.
- **editor:** Aphelion's Control panel: prefabs, revisions newest first, Revert button.
- **editor:** history files are written to `.aphelion/prefabs/<prefab uuid>.yaml` and read when the project opens. Ids of prefabs and of everything in the histories are registered on open.
- **editor:** a prefab file that can't be read is a warning in the status bar, it does not block the project.
- **core:** layout paths for prefab files and history files, `.aphelion/prefabs` is created with the project.

**Tests**
- **engine:** revert only what a revision changed, conflicts kept and reported, removed objects come back in place, added objects removed unless they have newer children, first revision, numbering, YAML round trip of a history, the revision rows, prefab update keeping ids.
- **editor:** prefab library, opening with prefabs / histories / broken files, ids registered without saving the registry, and the whole flow (create, apply, revert, place, reopen, no Aphelion's Control).

**Docs**
- `docs/APHELION_CONTROL.md`, `docs/PROJECT_FORMAT.md`, `docs/EDITOR_UI.md`.

**Known issues**
- Instances in scenes are not updated when a prefab changes (no prefab propagation yet).
- Prefabs are edited by applying an instance. There is no "open prefab" editing mode yet.
- "Apply" lines children up by position, so reordering children in an instance matches by position.
- Prefabs are one file per name, names are unique per project.
- A history file is rewritten whole on every save (fine for now).

#### [REFACTOR] The date helpers moved from the launcher to `flux-core` (`flux_core::clock`)
- **Labels:** `refactor`, `core`
- **Done in:** Step 5c (Aphelion's Control and prefab saving)
- **Description:** the date helpers moved from the launcher to `flux-core` (`flux_core::clock`).

#### [REFACTOR] `project_io` reads scenes and prefabs with one shared folder-listing function
- **Labels:** `refactor`, `editor`
- **Done in:** Step 5c (Aphelion's Control and prefab saving)
- **Description:** `project_io` reads scenes and prefabs with one shared folder-listing function.

#### [REFACTOR] `PrefabData` can be compared (`PartialEq`)
- **Labels:** `refactor`, `engine`
- **Done in:** Step 5c (Aphelion's Control and prefab saving)
- **Description:** `PrefabData` can be compared (`PartialEq`).

#### [PR] Step 5b: Undo / redo history
- **Labels:** `feature`, `editor`
- **Date:** 2026-11-10
- **Description:** Undo / redo of scene edits, with a History panel.

**Changes**
- **editor:** `history` module: undo / redo of scene edits, kept as snapshots of the scene (simple and always correct).
- **editor:** one edit is one step. A whole number drag is one step, typing a name is one step, a command that changes nothing is no step, a new edit after an undo drops the redo steps, at most 100 steps are kept.
- **editor:** History panel: the list of states the scene went through, click one to undo or redo up to it. It is in the default layout next to Project and Console.
- **editor:** Edit menu Undo / Redo with the step name and shortcut, greyed out when there is nothing to do. Ctrl+Z / Ctrl+Y work (the keybinds already existed).
- **editor:** the unsaved-changes marker goes away again when undo returns to the saved scene.
- **editor:** `HierarchyController::prune_missing` drops selected objects that no longer exist.

**Housekeeping**
- **workspace:** project version set to 1.0.0 and kept there for now.

**Tests**
- **editor:** undo / redo restore the scene, redo cleared by a new edit, merged steps, limit, groups (one step, unchanged = none, cancel), clear, the history rows, and the command flows (create, drag, cancel, rename, nothing changed, stale selection, jump several steps).

**Docs**
- `docs/EDITOR_UI.md`, `docs/ROADMAP.md`.
- Changelog files are named by step. There are no version numbers, the project stays at 1.0.0.

**Known issues**
- The history is not saved, closing the editor forgets it.
- Selection and expanded rows are not part of undo, only scene data is.
- A scene with tens of thousands of objects would need a lighter history (changes instead of copies). Nothing outside `history` would have to change.

#### [REFACTOR] `apply_all` records the history around every command that edits the scene
- **Labels:** `refactor`, `editor`
- **Done in:** Step 5b (Undo / redo history)
- **Description:** `apply_all` records the history around every command that edits the scene.

#### [REFACTOR] The default layout has seven panels (History added)
- **Labels:** `refactor`, `editor`
- **Done in:** Step 5b (Undo / redo history)
- **Description:** the default layout has seven panels (History added).

#### [PR] Step 5a: Projects
- **Labels:** `feature`, `core`, `launcher`, `editor`, `engine`
- **Date:** 2026-11-10
- **Description:** Project files, creating projects in the launcher, and opening and saving them in the editor.

**Changes**
- **core:** `project` module: `project.yaml` data, folder layout, name rules, creating / loading / saving a project folder. Shared by the launcher (creates) and the editor (opens).
- **core:** `GraphicsPipeline` (SGP = Simple, HGP = Heavy). The pipeline and Aphelion's Control are chosen at creation and there is no function that changes them afterwards.
- **launcher:** create a new project (name, folder, engine version, pipeline, Aphelion's Control), add an existing project (reads its `project.yaml`), changing a project's version also rewrites the project's file.
- **editor:** opens the project given with `--project` (scene, id registry), creates a "Main" scene when there is none, Ctrl+S / File > Save Scene, `*` in the title and a status bar note for unsaved changes, a real Project panel.
- **engine:** `IdController::ensure_uuid` / `ensure_component_id` (ids read from files) and `find_duplicate_ids` (a scene file that repeats an id is refused).
- **core:** `save_yaml` writes to a temp file and renames it, so a crash can't leave half a file.

**Tests**
- **core:** project names, creation, folder layout, Aphelion folder only when chosen, safe saving.
- **editor:** opening an empty project, save and reopen with ids, repeated ids refused.
- **launcher:** create / refuse / default version / version rewrite / import flows.
- **engine:** ensure ids, duplicate ids.

**Docs**
- `docs/PROJECT_FORMAT.md`, updates to `docs/LAUNCHER.md` and `docs/EDITOR_UI.md`.
- `docs/ROADMAP.md` now has an estimate of the remaining work.

**Known issues**
- No question about unsaved changes when closing the editor.
- Only the first scene file of a project is opened. Several scenes come with scene switching.
- The `.aphelion` folder is created but empty until Aphelion's Control is built (step 5c).
- A lost `Library/id_registry.yaml` forgets ids of objects that were already deleted.

#### [REFACTOR] The editor starts with a demo scene only when no project is given
- **Labels:** `refactor`, `editor`
- **Done in:** Step 5a (Projects)
- **Description:** the editor starts with a demo scene only when no project is given.

#### [REFACTOR] `SceneData` can be compared (`PartialEq`), used for the unsaved-changes marker
- **Labels:** `refactor`, `engine`
- **Done in:** Step 5a (Projects)
- **Description:** `SceneData` can be compared (`PartialEq`), used for the unsaved-changes marker.

#### [PR] Step 4c: Launcher and shared core
- **Labels:** `feature`, `launcher`, `core`, `editor`, `workspace`
- **Date:** 2026-11-10
- **Description:** A separate launcher that installs engine versions from GitHub, and a shared flux-core crate.

**Changes**
- **launcher:** new separate app (`/launcher`, `cargo run -p flux-launcher`) with its own window.
- **launcher:** reads the releases of a GitHub repository, picks the file for the platform, downloads it with progress, verifies the SHA-256 (when the release has a `.sha256` file), unpacks it safely and installs it in `<install folder>/versions/<version>`.
- **launcher:** version selection: default version, a version per project, install, uninstall (only inside the versions folder), pre-release toggle, "new version available" banner.
- **launcher:** "Install & Open": opening a project whose engine version is missing installs it first, then starts the editor.
- **launcher:** project list (name, folder, engine version, last opened).
- **launcher:** settings (GitHub owner/repo, install folder, update check) and an offline cache of the release list.
- **core:** `SettingsStore::for_app(name)`, one place that knows the settings folder.
- **editor:** accepts `--project <folder>` (shown in the window title for now).
- **workspace:** GitHub Actions workflow that builds the Windows editor on a version tag and attaches `flux-aphelion-<version>-windows-x64.zip` and its `.sha256`.

**Housekeeping**
- **workspace:** added `core` and `launcher` to the workspace.

**Tests**
- **launcher:** version ordering and parsing, GitHub release parsing, checksum, zip-slip and single-folder detection, date conversion, install/uninstall/launch command flows, jobs, installs, projects, settings, the view rows.
- **core:** YAML tests use their own sample type. **engine:** the id registry YAML test moved to `identity`.

**Docs**
- `docs/LAUNCHER.md`, `docs/RELEASING.md`, this changelog folder.
- `docs/PROGRESS.md` is gone, its content lives in the version files here.

**Known issues**
- The default repository `atropinex/flux-aphelion` is a guess. Change it in launcher Settings.
- No cancel button for downloads. Project and install folders are typed, there is no folder picker.
- Unpacking does not keep Unix executable permissions (Windows first).
- The launcher uses egui's default look, not the editor themes.
- The network and zip code can only be checked by running it. Everything else is covered by tests.

#### [REFACTOR] New crate `flux-core` holding the MIVC base, errors and YAML storage, moved out of the...
- **Labels:** `refactor`, `core`
- **Done in:** Step 4c (Launcher and shared core)
- **Description:** new crate `flux-core` holding the MIVC base, errors and YAML storage, moved out of the engine so small apps don't need the whole engine.

#### [REFACTOR] Re-exports `flux_core::{error, mivc, storage}`, so existing paths such as...
- **Labels:** `refactor`, `engine`
- **Done in:** Step 4c (Launcher and shared core)
- **Description:** re-exports `flux_core::{error, mivc, storage}`, so existing paths such as `flux_engine::mivc::Store` and `crate::mivc::...` keep working.

#### [REFACTOR] `ReadOnly` for views now accepts up to four models
- **Labels:** `refactor`, `core`
- **Done in:** Step 4c (Launcher and shared core)
- **Description:** `ReadOnly` for views now accepts up to four models.

#### [REFACTOR] The settings store moved to `flux-core` (same folder as before)
- **Labels:** `refactor`, `editor`
- **Done in:** Step 4c (Launcher and shared core)
- **Description:** the settings store moved to `flux-core` (same folder as before).

#### [PR] Step 4b: Editor window and drawing
- **Labels:** `feature`, `editor`, `engine`
- **Date:** 2026-11-09
- **Description:** The editor window (egui): docking, Hierarchy and Inspector panels, shortcuts and saved settings.

**Changes**
- **editor:** egui window (`cargo run -p flux-editor`) with a menu bar and a status bar.
- **editor:** dock view: tab groups, draggable dividers, close buttons, drag a tab to another group (edge = split, middle = tab) with a highlighted drop zone, Escape to cancel.
- **editor:** Hierarchy panel: select, Ctrl+select, expand, create, delete, right-click menu, drag a row onto another to reparent, drop in the empty area for the top level.
- **editor:** Inspector panel: name, active switch, Transform / RectTransform / Script components.
- **editor:** slide-to-change numbers in the Inspector: <-> cursor on hover, pointer hidden while dragging, Shift fine, Ctrl coarse, Escape cancels.
- **editor:** themes applied to every widget, shortcuts from the keybinds, layout / themes / keybinds saved as YAML when changed and on exit.
- **editor:** views only read models and push `UiCommand`s, `commands.rs` applies them through the controllers.
- **engine:** `Vec2` / `Vec3` `get` / `set` by axis.
- **engine:** `SceneController::update_component` (a component can be edited but not change kind).

**Build**
- **workspace:** `eframe 0.29` added, pinned because the API changes between versions.

**Tests**
- **editor:** command layer (number drag, cancel, create, refused reparent, theme, shortcuts), field read/write, settings store.

**Docs**
- `docs/EDITOR_UI.md`.

**Known issues**
- Scene, Game, Project, Animator, Timeline, Terrain, Profiler are placeholders.
- The hidden pointer is not locked or wrapped while dragging a number.
- No rename inside the hierarchy yet (rename in the Inspector). No undo/redo yet.
- The drawing code can only be checked by running it.

#### [PR] Step 4a: Editor logic
- **Labels:** `feature`, `editor`
- **Date:** 2026-11-09
- **Description:** Editor logic without a window: dock layout, themes, keybinds, slide-to-change numbers and the hierarchy.

**Changes**
- **editor:** `layout`: dock tree of tab groups and splits, move / close / open / resize panels, default layout, YAML round trip.
- **editor:** `theme`: Dark and Light (read-only), custom copies, colors saved as `#RRGGBB`.
- **editor:** `keybinds`: text action ids, rebinding with conflict check, exact modifier match, reset one or all.
- **editor:** `number_field`: hover / drag / cancel logic, speeds, min/max, integer, step snapping.
- **editor:** `hierarchy`: rows built by a read-only view, selection, expand, create, reparent (refuses parenting into its own child), delete.

**Tests**
- **editor:** tests for every folder above.

**Breaking changes**
- **engine:** `View::Model` became `View::Models<'a>`. No views existed before this version.

**Known issues**
- Undo/redo and Aphelion's Control come with the project step.

#### [REFACTOR] `View` now takes a bundle of read-only models (`type Models<'a> = (&'a A, &'a B)`) and a...
- **Labels:** `refactor`, `engine`
- **Done in:** Step 4a (Editor logic)
- **Description:** `View` now takes a bundle of read-only models (`type Models<'a> = (&'a A, &'a B)`) and a `ReadOnly` marker rejects `&mut`, so views still can't change data.

#### [PR] Step 3b: Script lifecycle events
- **Labels:** `feature`, `engine`
- **Date:** 2026-11-09
- **Description:** Script lifecycle events (Awake, Start, Update, OnIK, mouse ...) decided by the engine and carried out by a script host.

**Changes**
- **engine:** `lifecycle`: 37 events (Awake, OnEnable, Start, FixedUpdate, Update, OnIK, LateUpdate, OnPreRender, OnPostRender, OnMouse*, OnCollision*, OnTrigger*, OnBecame*, OnApplication*, ...).
- **engine:** `LifecycleController` decides who gets what: Awake / OnEnable / Start in order and once, OnDisable / OnDestroy when scripts or objects go away, nothing for switched-off scripts.
- **engine:** `MouseEventController`: hover + mouse input become Enter / Exit / Over / Down / Up / Click / Drag events.
- **engine:** `ScriptRunner` plugs into the game loop and sends every `Dispatch` to a `ScriptHost`.
- **engine:** `Script` component (script uuid + enabled) and `is_active_in_hierarchy`.

**Tests**
- **engine:** event order, enable/disable cycles, destroy, queued events, shutdown, full click, runner frames.

**Docs**
- `docs/LIFECYCLE.md`: every event, when it fires, and which system fires it.

**Known issues**
- Detecting collisions, visibility, picking and animation events comes with their own steps. Their events can already be sent with `queue_event` / `broadcast`.
- The real `ScriptHost` (C#) comes with the scripting step.

#### [PR] Step 3: Game loop, time, input, GC
- **Labels:** `feature`, `engine`
- **Date:** 2026-11-09
- **Description:** The game loop with fixed steps, time, input state and a resource garbage collector.

**Changes**
- **engine:** `time`: frame delta, elapsed time, fixed steps (1/60), time scale, lag-spike clamp.
- **engine:** `input`: key and mouse state (down / pressed / released), mouse delta, scroll; OS key repeat does not count as a new press.
- **engine:** `gc`: ref-counted resources with a grace period and safe handles (slot + generation). `collect` returns what to free. C# memory is left to the .NET GC.
- **engine:** `game_loop`: time -> gc -> fixed updates -> update -> render -> collect -> clear input, `tick_with_delta` for tests.

**Tests**
- **engine:** fixed steps, pause, clamp, key repeat, mouse delta, grace period, stale handles, loop order, input clearing.

**Docs**
- **docs:** plan changed: the real window moved out of this step (done in step 4b).

#### [REFACTOR] `Vec2` derives `Default` in `math` instead of an impl in the input module
- **Labels:** `refactor`, `engine`
- **Done in:** Step 3 (Game loop, time, input, GC)
- **Description:** `Vec2` derives `Default` in `math` instead of an impl in the input module.

#### [PR] Step 2: Scene core
- **Labels:** `feature`, `engine`
- **Date:** 2026-11-09
- **Description:** Scenes made of objects and components, Transform / RectTransform and prefabs.

**Changes**
- **engine:** `math`: `Vec2`, `Vec3`.
- **engine:** `scene`: GameObject, Scene, `Transform` and `RectTransform` components, `SceneController` (create, add / remove component, set parent, destroy, rename, active), read-only helpers in `query.rs`.
- **engine:** `prefab`: save a branch as a prefab, place copies with brand new uuids and component ids, the placed root remembers its prefab.
- **engine:** errors for missing objects / components and invalid operations.
- **engine:** rules enforced: one Transform or RectTransform per object, no parenting into own child, ids are never reused after destroying an object.

**Tests**
- **engine:** hierarchy links, cycles, destroy, second transform refused, prefab ids, scene YAML round trip.

**Docs**
- Scenes and prefabs section in `docs/ARCHITECTURE.md`.

#### [PR] Step 1: Foundation
- **Labels:** `feature`, `workspace`, `engine`
- **Date:** 2026-11-09
- **Description:** The Cargo workspace, the MIVC building blocks, unique ids and YAML storage.

**Changes**
- **workspace:** Cargo workspace with `engine`, `editor`, `scripting`, `grp`, `extensions` (atropinex as author in the root `Cargo.toml` only, not in the engine).
- **engine:** MIVC base: `Interface`, `Model` / `Store`, `View`, `Controller`. Only controllers can change a model (a `WriteToken` only they can create).
- **engine:** ids: `AssetUuid` (never changes, never repeats) and `ComponentId` (from 10000), `IdController` refuses duplicates.
- **engine:** YAML storage with a `format` / `version` / `data` header, wrong or newer files rejected.

**Tests**
- **engine:** unique uuids, component ids from 10000, duplicate refusal, YAML round trip.

**Docs**
- `README.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`.
