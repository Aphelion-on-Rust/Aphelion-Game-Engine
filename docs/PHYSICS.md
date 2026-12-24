# Physics

Step 8a is the base: **colliders**, **bodies** and **raycasts**. Step 8b makes bodies **move and collide**. Step 8d makes them **turn**. Step 8e adds **joints**. Step 8f adds the **character controller**. Step 8g adds **2D physics**.
Step 8c connects it to the editor: press Play to see it (`docs/PLAY_MODE.md`).
Still to come: wheels, and mesh and terrain colliders (they need meshes and terrain to exist first).

## Components

**Collider3D** gives an object a solid shape. Pick the shape, the Inspector only shows the fields that shape uses.

| Shape      | Fields it uses                                  |
|------------|--------------------------------------------------|
| `Box`      | `size` (the sides)                               |
| `Sphere`   | `radius`                                         |
| `Capsule`  | `radius`, `height` (the round ends count in the height) |
| `Cylinder` | `radius`, `height`                               |
| `Prism`    | `sides` (3 to 32), `radius` of the base, `height` |

Every shape also has `center` (where it is, in the object's own space), `trigger` (not solid, things pass through and
it only notices), `friction` (0 slippery, 1 grippy) and `bounciness` (0 none, 1 full).
Shapes stand along the Y axis.

**Body3D** makes an object a physical thing: `kind` (`Dynamic` is moved by forces, `Kinematic` only by code but
pushes others, `Static` never moves), `mass`, `gravity_scale`, `linear_damping`, `angular_damping`,
`lock_rotation`. The physics world uses all of them.

**Joint3D** connects this object to another one (or to a fixed point in the world), see *Joints* below.

**CharacterBody** makes an object a walking character, see *Characters* below.

**Collider2D**, **Body2D** and **Joint2D** are the same things for 2D, see *2D physics* below.

The Create menu has three ready-made objects: **Physics Cube**, **Physics Sphere** and **Floor**.

## Simulation (`flux_engine::physics::PhysicsWorld`)

`PhysicsWorld::from_scene(scene, settings)` builds a world from the active objects that have a Body3D or a collider.
An object with a collider but no Body3D is **static**. `world.step(dt)` moves time forward and returns the events.

- **Dynamic** bodies turn as well as move (see *Turning* below). They fall with gravity (`settings.gravity`, default 0, -9.81, 0), slow down by their damping, and are pushed
  out of whatever they hit. A lighter body is pushed more than a heavier one.
- **Kinematic** bodies move only with the velocity you give them (`set_velocity`). Dynamic bodies can't push through
  them and are carried by friction. **Static** bodies never move.
- **Bounce**: the bigger of the two colliders' `bounciness`. Slow touches (under 1 m/s) don't bounce, so things come to rest.
- **Friction**: the square root of the two colliders' `friction`, never stronger than how hard the two are pressed together.
- **Triggers** are not solid. When something goes into a trigger or leaves it, you get `TriggerEnter` / `TriggerExit`.
  Solid bodies that start or stop touching give `CollisionEnter` / `CollisionExit`. At least one of the two must be able to
  move (or be kinematic) for a trigger to notice it.
- Time is cut into small steps (`substeps`, default 4) and contacts are fixed several times per step (`iterations`,
  default 4) so stacks of boxes settle.
- `positions()` lists where every body that can move is, `raycast()` shoots a ray at the world as it is now,
  `add_impulse()` gives a sudden push.

How two shapes are tested: each shape can say which of its points is farthest in any direction (`convex.rs`), and
GJK and EPA (`gjk.rs`) use that to find out if two shapes overlap and the shortest way to push them apart.
It works the same for all five shapes and every pair of them.

## 2D physics (8g)

2D objects live in the **XY plane**. They are not a separate physics engine: a 2D body is a 3D body that is kept in the plane
(no moving along Z, only turning around Z), so everything above (collisions, friction, bounce, turning, triggers,
events, joints) works the same way.

| Component   | What it is |
|-------------|------------|
| `Collider2D` | `Box` (`size`), `Circle` (`radius`) or `Capsule` (`radius`, `height`, standing along Y), with `offset`, `trigger`, `friction`, `bounciness` |
| `Body2D`    | like Body3D: `kind` (Dynamic, Kinematic, Static), `mass`, `gravity_scale`, damping, and `freeze_rotation` (a body that never turns) |
| `Joint2D`   | `Fixed`, `Hinge` (turns around Z, limits in degrees), `Slider` (along `axis`, limits in meters), `Spring`; the same fields as Joint3D without the 3D axis |

- **The Z of a 2D object does not matter** for what it hits: a ball at Z = 5 lands on a floor at Z = 0. Its own Z is remembered
  and given back, so drawing order (sprites in front of each other) is not touched by physics.
- **Scale** makes the shape bigger: a box by X and Y, a circle by the bigger of the two, a capsule's radius by X and its height by Y.
- An object with any 2D component is a 2D object. A Collider2D without a Body2D never moves.
- 2D and 3D objects can be in the same scene. A 2D object is flat in the plane, so it is not meant to touch 3D things.
- The Create menu has **Physics 2D Box**, **Physics 2D Circle** and **Floor 2D**. In the editor the outline of the selected 2D
  colliders is drawn flat at the object's Z.
- In code: the same `PhysicsWorld`, with `BodyParams::plane = Some(z)` for a 2D body, and `extract_colliders_2d` for the shapes.

**Limits:** no polygon collider yet (only boxes, circles and capsules), no 2D character controller (the character controller is
3D, 2D platformer movement is done by giving a Body2D a velocity), and the 2D presets use a square sprite for the circle
(until there is a circle picture).

## Characters (8f)

A **CharacterBody** is an upright capsule (`height`, `radius`, `center`) that game code moves by telling it how fast to walk.
It slides along walls, climbs low ledges, follows slopes and jumps. It is not a physical body, so it does not use a
Body3D (an object with a CharacterBody ignores its own Body3D and colliders). In Play mode, **W A S D** or the **arrow keys**
walk every character along X and Z and **Space** jumps, until scripts take over.

- `step_height` is the highest ledge it walks up without jumping (a stair step). `max_slope_degrees` is the steepest
  slope it can stand on and walk up. On steeper ground it slides slowly down.
- Each step: walk sideways and get pushed out of what was hit (this makes it slide along walls instead of stopping),
  and if it was stopped short on the ground, try again from a step higher and land on top. Then jump or fall, get stopped
  by ground and ceilings, follow the ground down when walking down a slope or step, and find out if it stands on
  ground that is not too steep.
- To everything else the character is a kinematic capsule: dynamic bodies can't go through it, but nothing pushes it
  and it does not push them.
- In code: `PhysicsWorld::add_character`, `set_character_input(object, wish_velocity, jump_speed)`, `characters()`,
  `character_grounded()`. The walking part alone is `CharacterController::step` (`physics/character.rs`).
- In the editor the capsule of a selected character is drawn in light blue. **+ Create > Character** makes one.

**Limits:** the capsule always stands up straight (it does not tilt), it does not ride on moving platforms, it does not
push boxes, and on very fast movement (more than one radius per step) the slide is cut into smaller pieces but a very thin
wall can still be missed.

## Joints (8e)

A **Joint3D** component holds its object to another object (`connected`) or, when `connected` is empty, to a fixed point in the
world (`connected_anchor` is then a point in the world). `anchor` is where the joint is on this object and
`connected_anchor` where it is on the other one (in that object's own space). Both objects need a Body3D to move,
an object without one is treated as fixed in place.

| Kind     | What the two can still do |
|----------|---------------------------|
| `Fixed`  | nothing, they stay as they were compared to each other (glued) |
| `Ball`   | turn any way around the shared point (a chain link, a rope end, a pendulum) |
| `Hinge`  | turn around `axis` only (a door, a wheel). Optional limits in degrees |
| `Slider` | slide along `axis` only (a drawer, a piston). Optional limits in meters, measured from where it started |
| `Spring` | move freely, but a spring pulls the anchors to `rest_length` apart (`stiffness`, `damping`) |

- By default two joined objects do **not** collide with each other (`collide_connected` turns it on).
- `axis` is in this object's own space. Limits are measured from how the two were placed when Play started
  (a hinge at 0 degrees is how you placed it).
- The solver keeps the anchors together a little more every small step, so a joint under a heavy load can stretch a bit
  and then pull back.
- A spring is a force, so a very stiff spring on a very light body can overshoot. Raise `damping`, or lower `stiffness`.
- In the editor, the selected object's joints are drawn: a yellow cross at the anchor, a yellow line to the other
  anchor, and an orange line for the axis of a hinge or slider.
- In code: `PhysicsWorld::add_joint(JointParams)` (the scene builds them for you with `from_scene`).

## Turning (8d)

Bodies have a rotation and an angular velocity (`rotation()`, `angular_velocity()`, `set_angular_velocity()`).

- **Inertia** says how hard a body is to turn. Each solid collider takes a share of the body's mass by its volume and
  the body's inertia is worked out from the shapes and where they are (a long thin body is easy to spin along its length
  and hard to tip). A capsule and a prism are treated as cylinders, which is close enough for a game.
- **Contact points**: two touching shapes give one push direction (GJK and EPA), but a box lying on the floor touches along
  its whole bottom. `manifold.rs` finds up to 8 contact points by asking each shape for its farthest points in directions
  that lean away from the push direction (a box face gives its four corners, a box on its edge gives the two ends of the
  edge, a ball gives one point).
- At each contact point a push also **turns** the bodies: a hit above the middle tips a box over, a ball that slides starts
  to roll (its speed drops to 5/7 and its spin matches), a tilted box falls over and ends up lying flat.
- `angular_damping` slows spinning. `lock_rotation` makes a body that can't turn. Kinematic and static bodies don't turn.
- In Play mode the rotation is written into the Transform as Euler angles in degrees, inside the parent like the position.

The origin of an object is treated as its center of mass (colliders that are off to one side are fine for the shape,
but they do not move the center of mass).

**Limits:** there is no sleeping (a resting stack never freezes, it just stays still), no protection against very fast
bodies passing through thin things, no gyroscopic effects (a fast spinning body does not wobble), and every pair of
bodies is tested (fine for hundreds of bodies, a faster broad phase comes later). In the editor the world runs in Play mode (`docs/PLAY_MODE.md`).

## Scale

A collider follows the scale of its object: a box is scaled per axis, a sphere by the biggest scale, and a capsule,
cylinder or prism uses the bigger of X and Z for its radius and Y for its height. An object scaled to nothing, or an
inactive object, has no collider.

## Raycast

`flux_engine::physics::raycast(colliders, origin, direction, max_distance, include_triggers)` returns the first
collider hit as a `RayHit` (object, distance, point, normal). `extract_colliders(scene)` makes the list of colliders
with their world position, rotation and scaled size.

- Only a ray that comes from **outside** a shape hits it. A ray that starts inside does not hit it.
- Triggers are skipped unless `include_triggers` is true.
- The direction does not need to be length 1.

## In the editor

Select an object with a collider and its outline is drawn in the Scene view: **green** for a solid collider,
**cyan** for a trigger. (Outlines are lines drawn on top of everything, see `docs/RENDERING.md`.)

## Files

- `engine/src/components/collider.rs`, `body.rs` the data
- `engine/src/physics/world.rs` colliders in the world
- `engine/src/physics/raycast.rs` rays against every shape
- `engine/src/physics/convex.rs`, `gjk.rs` the collision test for every pair of shapes
- `engine/src/physics/manifold.rs` the contact points
- `engine/src/physics/sim.rs` the physics world (bodies, contacts, joints, characters)
- `engine/src/physics/character.rs` the character controller
- `engine/src/components/collider2d.rs`, `body2d.rs`, `joint2d.rs` the 2D data
- `engine/src/physics/world.rs` also turns 2D colliders into flat shapes (`extract_colliders_2d`)
- `engine/src/components/character.rs` the CharacterBody data
- `engine/src/components/joint.rs` the Joint3D data
- `grp/src/gizmos.rs` also draws joints
- `grp/src/gizmos.rs` the outline lines
