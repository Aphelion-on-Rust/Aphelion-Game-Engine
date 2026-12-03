# Physics

Step 8a is the base: **colliders**, **bodies** and **raycasts**. Step 8b makes bodies **move and collide**. Step 8d makes them **turn**.
Step 8c connects it to the editor: press Play to see it (`docs/PLAY_MODE.md`).
Still to come: 2D physics, joints, the character controller, wheels.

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
- `engine/src/physics/sim.rs` the physics world
- `grp/src/gizmos.rs` the outline lines
