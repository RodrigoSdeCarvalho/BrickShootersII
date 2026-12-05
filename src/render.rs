//! Drawing. The game is laid out on a fixed 814x560 logical canvas (the size
//! of the original window). Each frame it is rendered into an off-screen
//! target at an integer multiple of that size, picked to cover the window,
//! and then scaled down into the window with letterboxing. Resizing or going
//! fullscreen therefore keeps the layout and aspect ratio, and text stays
//! sharp because glyphs are rasterised at the target's resolution.

use macroquad::prelude::*;

use crate::assets::Textures;
use crate::config::*;
use crate::game::{Direction, Game, Phase};
use crate::input::Input;

const PANEL_CENTER_X: f32 = (INFO_AREA_X + CANVAS_WIDTH) / 2.0;
const HINT_COLOR: Color = Color::new(0.75, 0.78, 0.85, 1.0);
const DIM_COLOR: Color = Color::new(0.5, 0.5, 0.55, 1.0);

pub struct Renderer {
    textures: Textures,
    font: Option<Font>,
    target: Option<(u32, RenderTarget)>,
}

impl Renderer {
    pub fn new(textures: Textures, font: Option<Font>) -> Self {
        Renderer { textures, font, target: None }
    }

    pub fn draw(&mut self, game: &Game, input: &Input) {
        let scale = (screen_width() / CANVAS_WIDTH).min(screen_height() / CANVAS_HEIGHT);
        // Physical pixels per canvas unit decides the render target size.
        let factor = (scale * screen_dpi_scale()).ceil().clamp(1.0, 4.0) as u32;
        let target = self.target_for(factor);

        let mut camera = Camera2D::from_display_rect(Rect::new(0.0, 0.0, CANVAS_WIDTH, CANVAS_HEIGHT));
        camera.render_target = Some(target.clone());
        set_camera(&camera);

        let painter = Painter { font: self.font.as_ref(), factor: factor as f32 };
        clear_background(BLACK);
        self.draw_scene(game);
        draw_panel(&painter, game, input);

        // Present: scale the canvas into the window, centred.
        set_default_camera();
        clear_background(BLACK);
        let size = vec2(CANVAS_WIDTH, CANVAS_HEIGHT) * scale;
        draw_texture_ex(
            &target.texture,
            ((screen_width() - size.x) / 2.0).floor(),
            ((screen_height() - size.y) / 2.0).floor(),
            WHITE,
            DrawTextureParams { dest_size: Some(size), flip_y: true, ..Default::default() },
        );
    }

    fn target_for(&mut self, factor: u32) -> RenderTarget {
        match &self.target {
            Some((f, t)) if *f == factor => t.clone(),
            _ => {
                let t = render_target(CANVAS_WIDTH as u32 * factor, CANVAS_HEIGHT as u32 * factor);
                t.texture.set_filter(FilterMode::Linear);
                self.target = Some((factor, t.clone()));
                t
            }
        }
    }

    fn draw_scene(&self, game: &Game) {
        let maze = &self.textures.maze;
        draw_texture_ex(
            maze,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams { dest_size: Some(maze.size() * MAZE_SCALE), ..Default::default() },
        );

        // Like the original, ships and shots are hidden on the pause and
        // game-over screens.
        if game.phase() != Phase::Playing {
            return;
        }
        // Draw order of the C++ `toBeDrawn` list: player, enemies, shots.
        if game.player_visible() {
            sprite(&self.textures.player, game.player.pos, SHIP_SIZE, game.player.facing);
        }
        for enemy in game.enemies.iter().filter(|e| game.enemy_visible(e)) {
            sprite(&self.textures.enemy, enemy.pos, SHIP_SIZE, enemy.facing);
        }
        for shot in &game.shots {
            sprite(&self.textures.shot, shot.pos, SHOT_SIZE, Direction::Up);
        }
    }
}

fn sprite(texture: &Texture2D, center: Vec2, size: f32, facing: Direction) {
    draw_texture_ex(
        texture,
        center.x - size / 2.0,
        center.y - size / 2.0,
        WHITE,
        DrawTextureParams { dest_size: Some(vec2(size, size)), rotation: facing.rotation(), ..Default::default() },
    );
}

/// Text helper that rasterises glyphs at the render target's resolution.
struct Painter<'a> {
    font: Option<&'a Font>,
    factor: f32,
}

impl Painter<'_> {
    fn params(&self, size: f32, color: Color) -> TextParams<'_> {
        TextParams {
            font: self.font,
            font_size: (size * self.factor).round() as u16,
            font_scale: 1.0 / self.factor,
            color,
            ..Default::default()
        }
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        measure_text(text, self.font, (size * self.factor).round() as u16, 1.0 / self.factor).width
    }

    /// `y` is the baseline.
    fn text(&self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        draw_text_ex(text, x, y, self.params(size, color));
    }

    fn centered(&self, text: &str, y: f32, size: f32, color: Color) {
        self.text(text, PANEL_CENTER_X - self.width(text, size) / 2.0, y, size, color);
    }

    /// Shortens `text` with an ellipsis so it fits in `max_width`.
    fn fit(&self, text: &str, size: f32, max_width: f32) -> String {
        if self.width(text, size) <= max_width {
            return text.to_string();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let candidate = format!("{}…", chars.iter().collect::<String>().trim_end());
            if self.width(&candidate, size) <= max_width {
                return candidate;
            }
        }
        String::new()
    }
}

fn draw_panel(p: &Painter, game: &Game, input: &Input) {
    let pad = input.family();
    match game.phase() {
        Phase::Playing => {}
        Phase::Paused => {
            p.centered("Game Paused", 122.0, 24.0, WHITE);
            p.centered("P: resume    Q: quit", 150.0, 14.0, HINT_COLOR);
            if let Some(f) = pad {
                p.centered(
                    &format!("{}: resume    {}: quit", f.pause_label(), f.select_label()),
                    170.0,
                    14.0,
                    HINT_COLOR,
                );
            }
        }
        Phase::GameOver => {
            p.centered("Game Over", 122.0, 24.0, WHITE);
            p.centered("R: restart", 150.0, 14.0, HINT_COLOR);
            if let Some(f) = pad {
                p.centered(&format!("{}: restart", f.pause_label()), 170.0, 14.0, HINT_COLOR);
            }
        }
    }

    // Score block, at the original position (644, 225).
    let x = INFO_AREA_X + 75.0;
    p.text(&format!("Score: {}", game.score), x, 247.0, 24.0, WHITE);
    p.text(&format!("Speed: {}", game.level), x, 275.0, 24.0, WHITE);
    p.text(&format!("Lives: {}", game.lives()), x, 303.0, 24.0, WHITE);

    // Connected controllers.
    let pads = input.pads();
    let max_width = CANVAS_WIDTH - INFO_AREA_X - 24.0;
    if pads.is_empty() {
        p.centered("No controller connected", 530.0, 13.0, DIM_COLOR);
    } else {
        let label = if pads.len() == 1 { "Controller" } else { "Controllers" };
        let first_y = 530.0 - 17.0 * pads.len().min(3) as f32;
        p.centered(label, first_y, 13.0, DIM_COLOR);
        for (i, info) in pads.iter().take(3).enumerate() {
            p.centered(&p.fit(&info.name, 13.0, max_width), first_y + 17.0 * (i + 1) as f32, 13.0, HINT_COLOR);
        }
    }
}
