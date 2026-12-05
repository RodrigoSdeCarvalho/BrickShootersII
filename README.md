# Brick Shooters II

A classic top-down spaceship shooter, written in Rust. It runs natively on
**Linux** and **Windows** and plays with a keyboard, a **PS5 DualSense** or an
**Xbox One / Series** controller (and most other gamepads).

The game was first written in C++ with SFML, on top of a user-level threading
library that I built with two friends for our Operating Systems course. This
version is a full rewrite in Rust. The C++ code is still in the git history
(commit `248864e`), and `docs/` holds the original report and class diagrams.

## Download / build

Every push builds Linux and Windows binaries in GitHub Actions
(`.github/workflows/build.yml`). Download them from the run's **Artifacts**.
Each binary is self-contained: sprites, sounds and the font are embedded in
it, so it can be run from anywhere.

To build it yourself, install Rust (1.89 or newer) from <https://rustup.rs>.

### Linux

```bash
# Debian / Ubuntu build dependencies (Fedora: systemd-devel alsa-lib-devel)
sudo apt install pkg-config libudev-dev libasound2-dev

cargo run --release
```

At runtime it needs `libudev`, `libasound`, `libX11`, `libXi` and `libGL`,
which every desktop distribution ships. It runs on X11 and on Wayland
(through XWayland).

### Windows

Install Rust with the default MSVC toolchain (rustup will offer the Visual
Studio Build Tools if they are missing), then:

```powershell
cargo run --release
```

The result is `target\release\brick_shooters_ii.exe`, a GUI application with
no console window and no DLLs to ship.

You can also cross-compile the Windows build from Linux with MinGW:

```bash
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

## How to play

Shoot the enemy ships and don't get hit. Every 4 kills the enemies speed up,
up to speed 3. You have 3 lives; after a hit you are invulnerable (and blink)
for 3 seconds. Destroyed enemies come back after 2 seconds.

| Action            | Keyboard        | PS5 DualSense / PS4         | Xbox One / Series        |
|-------------------|-----------------|-----------------------------|--------------------------|
| Move              | Arrows or WASD  | D-pad or left stick         | D-pad or left stick      |
| Shoot             | Space           | Cross, Square, R1/R2, L1/L2 | A, X, RB/RT, LB/LT       |
| Pause / resume    | P or Esc        | Options                     | Menu                     |
| Restart           | R               | Triangle or Create          | Y or View                |
| Restart (game over) | R             | Options                     | Menu                     |
| Quit              | Q               | Create, while paused        | View, while paused       |
| Fullscreen        | F11 or Alt+Enter | –                          | –                        |

Ships move along one axis at a time. If you hold more than one direction, the
one you pressed last wins, across keyboard and controllers alike. Controllers
can be plugged in or unplugged at any time, and several can be used at once.
The score panel lists the connected controllers, and pads that support it
rumble when you are hit.

### Controller notes

- **Linux**: controllers are read through evdev (`/dev/input/event*`). On
  systemd distributions your desktop session already has access to them. A
  DualSense works over USB and Bluetooth with the kernel's `hid-playstation`
  driver (Linux 5.12+). An Xbox pad works with `xpad` over USB, or with
  `xpadneo` / `xone` for wireless.
- **Windows**: controllers are read through Windows.Gaming.Input. Xbox pads
  work out of the box, rumble included. A DualSense also works for input,
  but Windows exposes no rumble for it.
- **Steam**: if Steam is running with Steam Input enabled for the controller,
  it may take the pad over. Disable Steam Input for it, or add the game to
  Steam as a non-Steam game.

## Code layout

```
src/
  main.rs         window setup and the main loop
  config.rs       every gameplay constant (speeds, timers, sizes)
  game/           the simulation: pure logic, no window/audio/input
    mod.rs        Game: update order, collisions, scoring, levels, restart
    player.rs     movement, shooting, lives, invulnerability
    enemy.rs      the enemy AI (chase / keep distance / wander, avoidance)
    shot.rs       projectiles
    direction.rs  the four movement directions
    rng.rs        seeded xorshift64* PRNG
  input.rs        keyboard + gamepads (gilrs) -> Commands, rumble
  render.rs       letterboxed, resolution-independent drawing
  assets.rs       embedded sprites/sounds/font, sound effects
assets/           sprites, sounds and the font (embedded at compile time)
```

Run the tests with `cargo test`. The simulation has no dependency on the
window or on devices, so the tests run headless.

### From cooperative threads to a single loop

In the C++ version each entity (window, keyboard, player, collision handler
and one per enemy) ran on its own user-level thread (`ucontext`) under a
cooperative round-robin scheduler, and each thread ran one iteration of its
loop before calling `Thread::yield()`. Only the window thread ever blocked,
on the 60 FPS frame limiter, so in effect every thread ran exactly once per
frame, in a fixed order, with no preemption.

The Rust version keeps that model and drops the machinery: `Game::step`
calls each former thread body once per fixed 1/60 s step, in the same order.
There is no interleaving left, so the semaphores that only existed to keep
the threading library happy go too. `ucontext` doesn't exist on Windows
anyway, so the old design could never have been ported there as it was.

### Changes from the C++ version

The gameplay constants are unchanged. A few bugs were fixed on the way:

- Enemies that got "stuck" avoiding each other near a wall froze in place,
  often for the rest of the game. They now turn back from the wall instead.
- The right and bottom wall checks could never trigger: their thresholds lay
  outside the range the ship's position was clamped to. All four walls now
  behave the same.
- The player moved at half speed while invulnerable, because skipped blink
  frames also skipped movement. Blinking is now visual only.
- Shots flew over the score panel and below the bottom of the window before
  despawning. They now despawn at the playfield's edges.
- Some uninitialised timers, and one path in the avoidance code that never
  returned a value (undefined behaviour in C++), now behave predictably.
- Game timing no longer depends on the monitor's refresh rate.
