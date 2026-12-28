//! Resources for Godot 4.3 and later as text: a sprite with its animations, and a level with its collision shapes.
//! The pictures are named without a folder, which Godot looks up next to the resource.
use crate::{atlas::pack, image::Image, normal, tileset, view::order};
use pf_core::*;
use std::fmt::Write;

/// Collision layers: what holds the player, what ends the attempt, what can be climbed.
const LAYERS: [&str; 3] = ["ground", "hazard", "ladder"];

fn vector(v: (i32, i32)) -> String {
    format!("Vector2i({}, {})", v.0, v.1)
}

/// What the text refers to, and the pictures with their names.
pub type Files = (String, Vec<(String, Image)>);

/// Declares a picture as `id`, with its normal map if it has one. Gives the files, and the texture to use.
fn picture(
    o: &mut (String, String),
    id: &str,
    file: &str,
    picture: Image,
    normals: Option<Image>,
) -> (Vec<(String, Image)>, String) {
    let _ = writeln!(o.0, "[ext_resource type=\"Texture2D\" path=\"{file}\" id=\"{id}\"]");
    let mut files = vec![(file.to_string(), picture)];
    let Some(n) = normals else { return (files, format!("ExtResource(\"{id}\")")) };
    let name = normal::name(file);
    let _ = writeln!(o.0, "[ext_resource type=\"Texture2D\" path=\"{name}\" id=\"{id}_normals\"]");
    let _ = write!(o.1, "[sub_resource type=\"CanvasTexture\" id=\"{id}_lit\"]\ndiffuse_texture = ExtResource(\"{id}\")\n");
    let _ = write!(o.1, "normal_texture = ExtResource(\"{id}_normals\")\n\n");
    files.push((name, n));
    (files, format!("SubResource(\"{id}_lit\")"))
}

/// One texture for each frame, under names that begin with `id`.
fn textures(o: &mut String, picture: &str, id: &str, s: &Sprite, at: &[(i32, i32)]) {
    for (i, (x, y)) in at.iter().enumerate() {
        let _ = write!(o, "[sub_resource type=\"AtlasTexture\" id=\"{id}_{i}\"]\natlas = {picture}\n");
        let _ = write!(o, "region = Rect2({x}, {y}, {}, {})\n\n", s.w, s.h);
    }
}

/// The animations of a sprite: its tags, or all frames as `default`.
fn animations(o: &mut String, id: &str, s: &Sprite) {
    let tags: Vec<Option<&Tag>> = if s.tags.is_empty() { vec![None] } else { s.tags.iter().map(Some).collect() };
    let l: Vec<String> = tags
        .into_iter()
        .map(|t| {
            // A frame lasts for its duration divided by the speed, in seconds.
            let one = |f: usize| {
                format!("{{\n\"duration\": {:?},\n\"texture\": SubResource(\"{id}_{f}\")\n}}", s.frames[f].ms as f64 / 100.0)
            };
            let frames: Vec<String> = order(s, t).into_iter().map(one).collect();
            let (name, once) = t.map_or(("default", false), |t| (&t.name, t.once));
            format!("{{\n\"frames\": [{}],\n\"loop\": {},\n\"name\": &\"{name}\",\n\"speed\": 10.0\n}}", frames.join(", "), !once)
        })
        .collect();
    let _ = writeln!(o, "animations = [{}]", l.join(", "));
    if let Some(p) = s.pivot_of(0) {
        let _ = writeln!(o, "metadata/pivot = {}", vector(p));
    }
    // What is drawn of the first frame: a good start for a collision shape.
    if let Some((x, y, w, h)) = s.flat(0).bounds() {
        let _ = writeln!(o, "metadata/bounds = Rect2i({x}, {y}, {w}, {h})");
    }
}

/// `SpriteFrames` for an `AnimatedSprite2D`, and the picture that it refers to as `image`.
pub fn sprite(p: &Project, s: &Sprite, image: &str, normals: bool) -> Result<Files, String> {
    let (i, at) = pack(p, &[s])?;
    let normals = if normals { Some(normal::packed(p, &[s])?) } else { None };
    let mut head = Default::default();
    let (files, texture) = picture(&mut head, "1", image, i, normals);
    let steps = at.len() + if files.len() > 1 { 4 } else { 2 };
    let mut o = format!("[gd_resource type=\"SpriteFrames\" load_steps={steps} format=3]\n\n{}\n{}", head.0, head.1);
    textures(&mut o, &texture, "frame", s, &at);
    o += "[resource]\n";
    animations(&mut o, "frame", s);
    Ok((o, files))
}

/// A scene with the tiles, the spawn, the goal and the items. Gives the pictures of the tiles, and of the things if any
/// has a sprite, which it refers to as `tiles` and `things`.
pub fn level(p: &Project, m: &Map, tiles: &str, things: &str, normals: bool) -> Result<Files, String> {
    let ts = tileset(p, m);
    let n = m.tile as i32;
    let half = n as f64 / 2.0;
    let marks: Vec<(i32, i32)> =
        (0..m.h).flat_map(|y| (0..m.w).map(move |x| (x, y))).filter(|q| m.kind(q.0, q.1).marker()).collect();
    // The spawn has no picture: the game puts its own player there.
    let look = |x: i32, y: i32| m.at(x, y).sprite.as_ref().filter(|_| m.kind(x, y) != Kind::Spawn).and_then(|s| p.sprite(s));
    let mut shown: Vec<&Sprite> = vec![];
    for s in marks.iter().filter_map(|q| look(q.0, q.1)) {
        if shown.iter().all(|k| k.name != s.name) {
            shown.push(s);
        }
    }
    let packed = if shown.is_empty() { None } else { Some(pack(p, &shown)?) };

    let mut head = Default::default();
    let (mut files, ground) =
        picture(&mut head, "tiles", tiles, ts.image(), if normals { Some(normal::tiles(p, m, &ts)) } else { None });
    let mut things_at = None;
    if let Some((i, at)) = packed {
        let n = if normals { Some(normal::packed(p, &shown)?) } else { None };
        let (l, texture) = picture(&mut head, "things", things, i, n);
        files.extend(l);
        things_at = Some((texture, at));
    }
    let mut o = format!("{}\n{}", head.0, head.1);
    let mut first = 0;
    for (i, s) in shown.iter().enumerate() {
        let id = format!("thing{i}");
        if let Some((texture, at)) = &things_at {
            textures(&mut o, texture, &id, s, &at[first..first + s.frames.len()]);
        }
        first += s.frames.len();
        let _ = writeln!(o, "[sub_resource type=\"SpriteFrames\" id=\"{id}\"]");
        animations(&mut o, &id, s);
        o.push('\n');
    }
    let _ = write!(o, "[sub_resource type=\"RectangleShape2D\" id=\"cell\"]\nsize = Vector2({n}, {n})\n\n");
    let _ = write!(o, "[sub_resource type=\"TileSetAtlasSource\" id=\"source\"]\ntexture = {ground}\n");
    let _ = writeln!(o, "texture_region_size = {}", vector((n, n)));
    let grounds = ts.grounds();
    for (i, k) in ts.kinds.iter().enumerate() {
        let t = format!("{}:{}/0", i as i32 % ts.columns, i as i32 / ts.columns);
        let _ = writeln!(o, "{t} = 0");
        let layer = match k {
            Kind::Solid | Kind::Oneway => Some(0),
            Kind::Hazard => Some(1),
            Kind::Ladder => Some(2),
            _ => None,
        };
        if let Some(l) = layer {
            // The shape has its origin in the middle of the tile. A platform is as thick as in the Tiled file.
            let low = if *k == Kind::Oneway { (n / 4).max(1) as f64 - half } else { half };
            let _ = writeln!(
                o,
                "{t}/physics_layer_{l}/polygon_0/points = PackedVector2Array(-{half}, -{half}, {half}, -{half}, {half}, {low}, -{half}, {low})"
            );
            if *k == Kind::Oneway {
                let _ = writeln!(o, "{t}/physics_layer_{l}/polygon_0/one_way = true");
            }
        }
        // Which sides go on, so that the editor can paint with it.
        if let (Some(s), Some(c)) = (ts.sides[i], grounds.iter().position(|k| *k == ts.keys[i])) {
            let _ = writeln!(o, "{t}/terrain_set = 0\n{t}/terrain = {c}");
            for (b, side) in [(2, "right"), (4, "bottom"), (8, "left"), (1, "top")] {
                if s & b != 0 {
                    let _ = writeln!(o, "{t}/terrains_peering_bit/{side}_side = {c}");
                }
            }
        }
        let _ = writeln!(o, "{t}/custom_data_0 = \"{}\"", k.name());
    }
    let _ = write!(o, "\n[sub_resource type=\"TileSet\" id=\"set\"]\ntile_size = {}\n", vector((n, n)));
    for i in 0..LAYERS.len() {
        let _ = writeln!(o, "physics_layer_{i}/collision_layer = {}", 1 << i);
        if i > 0 {
            let _ = writeln!(o, "physics_layer_{i}/collision_mask = 0");
        }
    }
    if !grounds.is_empty() {
        // Only the four sides count, and not the corners.
        let _ = writeln!(o, "terrain_set_0/mode = 2");
    }
    for (i, k) in grounds.iter().enumerate() {
        let name = m.tiles.iter().find(|t| t.key == *k).and_then(|t| t.sprite.as_deref()).unwrap_or("ground");
        let c = [(0.23, 0.36, 0.79), (0.69, 0.24, 0.33), (0.22, 0.72, 0.39), (0.94, 0.49, 0.34)][i % 4];
        let _ = writeln!(o, "terrain_set_0/terrain_{i}/name = \"{name}\"");
        let _ = writeln!(o, "terrain_set_0/terrain_{i}/color = Color({}, {}, {}, 1)", c.0, c.1, c.2);
    }
    let _ =
        writeln!(o, "custom_data_layer_0/name = \"kind\"\ncustom_data_layer_0/type = 4\nsources/0 = SubResource(\"source\")\n");

    // A node name cannot have a dot.
    let _ = writeln!(o, "[node name=\"{}\" type=\"Node2D\"]\ntexture_filter = 1", m.name.replace('.', "_"));
    let q = m.player;
    let _ = writeln!(
        o,
        "metadata/player = {{\n\"collider_h\": {},\n\"collider_w\": {},\n\"double\": {},\n\"drop\": {},\n\"jump_height_tiles\": {},\n\"max_gap_tiles\": {},\n\"wall\": {}\n}}",
        q.collider_h, q.collider_w, q.double, q.drop, q.jump_height_tiles, q.max_gap_tiles, q.wall
    );
    let layers: Vec<String> = LAYERS.iter().enumerate().map(|(i, l)| format!("\"{l}\": {}", i + 1)).collect();
    let _ = writeln!(o, "metadata/collision_layers = {{\n{}\n}}\n", layers.join(",\n"));
    // A version, then for each cell its place, source, tile and alternative, in two bytes each.
    let mut data: Vec<u8> = vec![0, 0];
    for (i, c) in ts.cells.iter().enumerate() {
        if let Some(c) = c {
            let (i, c) = (i as i32, *c as i32);
            for v in [i % m.w, i / m.w, 0, c % ts.columns, c / ts.columns, 0] {
                data.extend((v as i16).to_le_bytes());
            }
        }
    }
    let data: Vec<String> = data.iter().map(u8::to_string).collect();
    let _ = writeln!(
        o,
        "[node name=\"Tiles\" type=\"TileMapLayer\" parent=\".\"]\ntile_map_data = PackedByteArray({})",
        data.join(", ")
    );
    let _ = writeln!(o, "tile_set = SubResource(\"set\")");
    let mut count = [0; 3];
    for (x, y) in marks {
        let k = m.kind(x, y);
        let (word, i, kind) = match k {
            Kind::Spawn => ("Spawn", 0, "Marker2D"),
            Kind::Goal => ("Goal", 1, "Area2D"),
            _ => ("Item", 2, "Area2D"),
        };
        count[i] += 1;
        let name = if count[i] == 1 { word.to_string() } else { format!("{word}{}", count[i]) };
        let _ = writeln!(o, "\n[node name=\"{name}\" type=\"{kind}\" parent=\".\" groups=[\"{}\"]]", k.name());
        let _ = writeln!(o, "position = Vector2({}, {})", (x * n) as f64 + half, (y * n) as f64 + half);
        if let Some(s) = &m.at(x, y).sprite {
            let _ = writeln!(o, "metadata/sprite = \"{s}\"");
        }
        if k == Kind::Spawn {
            continue;
        }
        let _ = writeln!(o, "\n[node name=\"Shape\" type=\"CollisionShape2D\" parent=\"{name}\"]\nshape = SubResource(\"cell\")");
        if let Some(s) = look(x, y) {
            let i = shown.iter().position(|k| k.name == s.name).unwrap_or(0);
            let play = s.tags.first().map_or("default", |t| &t.name);
            // It stands on the lower edge of its cell.
            let at = (((n - s.w) / 2) as f64 - half, half - s.h as f64);
            let _ = writeln!(o, "\n[node name=\"Picture\" type=\"AnimatedSprite2D\" parent=\"{name}\"]");
            let _ = writeln!(o, "position = Vector2({}, {})\nsprite_frames = SubResource(\"thing{i}\")", at.0, at.1);
            let _ = writeln!(o, "animation = &\"{play}\"\nautoplay = \"{play}\"\ncentered = false");
        }
    }
    let steps = o.matches("_resource type=").count() + 1;
    Ok((format!("[gd_scene load_steps={steps} format=3]\n\n{o}"), files))
}
