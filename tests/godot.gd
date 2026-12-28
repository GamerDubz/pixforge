# Loads what pixforge wrote in the engine itself. tests/godot.sh runs it.
extends SceneTree

var bad := 0

func same(what: String, a: Variant, b: Variant) -> void:
	if a != b:
		bad += 1
		printerr("%s: %s, and it should be %s" % [what, a, b])

func _initialize() -> void:
	run()

func run() -> void:
	var hero: SpriteFrames = load("res://art/hero.tres")
	same("animations", Array(hero.get_animation_names()), ["idle", "jump", "walk"])
	same("frames", [hero.get_frame_count("idle"), hero.get_frame_count("walk"), hero.get_frame_count("jump")], [2, 4, 1])
	same("loops", [bool(hero.get_animation_loop("walk")), bool(hero.get_animation_loop("jump"))], [true, false])
	same("seconds", snappedf(hero.get_frame_duration("idle", 0) / hero.get_animation_speed("idle"), 0.001), 0.42)
	same("size", hero.get_frame_texture("walk", 0).get_size(), Vector2(16, 17))
	same("pivot", hero.get_meta("pivot"), Vector2i(8, 16))

	var level: Node2D = load("res://art/level1.tscn").instantiate()
	root.add_child(level)
	# The tree only takes it in, with its groups and shapes, once the engine runs.
	for i in 3:
		await physics_frame
	var tiles: TileMapLayer = level.get_node("Tiles")
	same("jump", level.get_meta("player")["jump_height_tiles"], 3)
	same("map", tiles.get_used_rect().size, Vector2i(24, 7))
	same("goal", level.get_node("Goal").position, Vector2(360, 104))
	same("items", get_nodes_in_group("item").size(), 3)
	same("coin", level.get_node("Item/Picture").sprite_frames.get_frame_count("spin"), 4)
	var kinds := {}
	for c in tiles.get_used_cells():
		var d := tiles.get_cell_tile_data(c)
		var k: String = d.get_custom_data("kind")
		kinds[k] = kinds.get(k, 0) + 1
		var layer := 1 if k == "hazard" else 0
		same("shape at %s" % c, d.get_collision_polygons_count(layer), 1)
		same("one way at %s" % c, d.is_collision_polygon_one_way(layer, 0) if layer == 0 else false, k == "oneway")
	same("kinds", kinds.keys().size(), 3)
	# The ground is a terrain. Painting its cells anew must choose the tiles that are there already.
	var set_ := tiles.tile_set
	same("terrains", [set_.get_terrain_sets_count(), set_.get_terrain_set_mode(0), set_.get_terrain_name(0, 0)], [1, TileSet.TERRAIN_MODE_MATCH_SIDES, "dirt"])
	var solid: Array[Vector2i] = []
	for c in tiles.get_used_cells():
		if tiles.get_cell_tile_data(c).terrain == 0:
			solid.append(c)
	var before := {}
	for c in solid:
		before[c] = tiles.get_cell_atlas_coords(c)
	tiles.set_cells_terrain_connect(solid, 0, 0)
	var area := Rect2i(1, 1, 22, 8)
	for c in solid:
		# At the edge of the map the ground goes on in the picture, which the engine cannot know.
		if area.has_point(c):
			same("painted at %s" % c, tiles.get_cell_atlas_coords(c), before[c])
	# The physics of the engine agree about what is ground and what is not.
	var space := level.get_world_2d().direct_space_state
	var hit := func(cell: Vector2i, mask: int) -> bool:
		var q := PhysicsPointQueryParameters2D.new()
		q.position = tiles.map_to_local(cell)
		q.collision_mask = mask
		return not space.intersect_point(q).is_empty()
	for c in tiles.get_used_cells():
		var k: String = tiles.get_cell_tile_data(c).get_custom_data("kind")
		if k != "oneway":
			same("ground at %s" % c, hit.call(c, 1), k == "solid")
			same("hazard at %s" % c, hit.call(c, 2), k == "hazard")
	same("air", hit.call(Vector2i(0, 0), 3), false)
	# With normal maps every picture is a texture for lights, of the same size.
	var lit: SpriteFrames = load("res://lit/hero.tres")
	var scene: Node2D = load("res://lit/level1.tscn").instantiate()
	var ground: TileSetAtlasSource = scene.get_node("Tiles").tile_set.get_source(0)
	var coin: SpriteFrames = scene.get_node("Item/Picture").sprite_frames
	for t in [lit.get_frame_texture("walk", 0).atlas, ground.texture, coin.get_frame_texture("spin", 0).atlas]:
		same("lit", t is CanvasTexture, true)
		same("size of normals", t.normal_texture.get_size(), t.diffuse_texture.get_size())
	same("lit frame", lit.get_frame_texture("walk", 0).get_size(), Vector2(16, 17))
	scene.free()
	print("Godot ", Engine.get_version_info().string, ": ", "the files are right" if bad == 0 else "%d mistakes" % bad)
	quit(1 if bad else 0)
