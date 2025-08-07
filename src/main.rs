use bevy::prelude::*;
use bevy_inspector_egui::quick::WorldInspectorPlugin;
use bevy_rapier3d::prelude::*;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins,
            RapierPhysicsPlugin::<NoUserData>::default(),
            RapierDebugRenderPlugin::default(),
            WorldInspectorPlugin::new(),
        ))
        .add_systems(Startup, (setup_scene, setup_audio))
        .add_systems(
            Update,
            (
                player_movement,
                mouse_look,
                emit_sound_ping,
                update_sound_reflections,
                play_audio_feedback,
            ),
        )
        .run();
}

#[derive(Component)]
struct Player;

#[derive(Component)]
struct PlayerCamera;

#[derive(Component)]
struct SoundEmitter {
    timer: Timer,
    ping_interval: f32,
}

#[derive(Component)]
struct SoundWave {
    origin: Vec3,
    direction: Vec3,
    speed: f32,
    max_distance: f32,
    traveled_distance: f32,
    bounces_remaining: u32,
}

#[derive(Component)]
struct ReflectiveSurface {
    material_type: SurfaceMaterial,
}

#[derive(Component)]
struct AudioFeedback {
    material: SurfaceMaterial,
    distance: f32,
    timer: Timer,
    volume: f32,
    frequency: f32,
}

#[derive(Resource)]
struct SoundAssets {
    beep_sound: Handle<AudioSource>,
}

#[derive(Debug, Clone)]
enum SurfaceMaterial {
    Metal,
    Wood,
    Stone,
    Fabric,
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Ground plane
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Plane3d::default().mesh().size(20.0, 20.0)),
            material: materials.add(Color::srgb(0.3, 0.5, 0.3)),
            ..default()
        },
        RigidBody::Fixed,
        Collider::cuboid(10.0, 0.1, 10.0),
        ReflectiveSurface {
            material_type: SurfaceMaterial::Stone,
        },
    ));

    // Test box for sound reflection
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Cuboid::new(2.0, 2.0, 2.0)),
            material: materials.add(Color::srgb(0.8, 0.7, 0.6)),
            transform: Transform::from_translation(Vec3::new(5.0, 1.0, 5.0)),
            ..default()
        },
        RigidBody::Fixed,
        Collider::cuboid(1.0, 1.0, 1.0),
        ReflectiveSurface {
            material_type: SurfaceMaterial::Wood,
        },
    ));

    // Another test box
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Cuboid::new(1.0, 3.0, 1.0)),
            material: materials.add(Color::srgb(0.6, 0.6, 0.8)),
            transform: Transform::from_translation(Vec3::new(-3.0, 1.5, -2.0)),
            ..default()
        },
        RigidBody::Fixed,
        Collider::cuboid(0.5, 1.5, 0.5),
        ReflectiveSurface {
            material_type: SurfaceMaterial::Metal,
        },
    ));

    // Player (invisible cube for collision and movement)
    commands.spawn((
        PbrBundle {
            mesh: meshes.add(Cuboid::new(1.0, 2.0, 1.0)),
            material: materials.add(StandardMaterial {
                base_color: Color::srgba(1.0, 0.0, 0.0, 0.3), // Semi-transparent red for debugging
                alpha_mode: AlphaMode::Blend,
                ..default()
            }),
            transform: Transform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
            ..default()
        },
        RigidBody::Dynamic,
        Collider::capsule_y(1.0, 0.5),
        LockedAxes::ROTATION_LOCKED, // Prevent player from falling over
        Player,
        SoundEmitter {
            timer: Timer::from_seconds(2.0, TimerMode::Repeating),
            ping_interval: 2.0,
        },
    ));

    // Camera (first-person view)
    commands.spawn((
        Camera3dBundle {
            transform: Transform::from_translation(Vec3::new(0.0, 2.0, 0.0)),
            ..default()
        },
        PlayerCamera,
    ));

    // Light
    commands.spawn(PointLightBundle {
        point_light: PointLight {
            intensity: 2000.0,
            shadows_enabled: true,
            ..default()
        },
        transform: Transform::from_translation(Vec3::new(4.0, 8.0, 4.0)),
        ..default()
    });

    // Ambient light
    commands.insert_resource(AmbientLight {
        color: Color::WHITE,
        brightness: 100.0,
    });
}

fn player_movement(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut player_query: Query<&mut Transform, (With<Player>, Without<PlayerCamera>)>,
    mut camera_query: Query<&mut Transform, (With<PlayerCamera>, Without<Player>)>,
    time: Res<Time>,
) {
    let Ok(mut player_transform) = player_query.get_single_mut() else {
        return;
    };
    let Ok(camera_transform) = camera_query.get_single() else {
        return;
    };

    let speed = 5.0;
    let mut movement = Vec3::ZERO;

    // Get camera forward direction for movement
    let forward = -camera_transform.local_z();
    let right = camera_transform.local_x();

    // Movement input relative to camera direction
    if keyboard_input.pressed(KeyCode::KeyW) || keyboard_input.pressed(KeyCode::ArrowUp) {
        movement += *forward; // Forward relative to camera
    }
    if keyboard_input.pressed(KeyCode::KeyS) || keyboard_input.pressed(KeyCode::ArrowDown) {
        movement -= *forward; // Backward relative to camera
    }
    if keyboard_input.pressed(KeyCode::KeyA) || keyboard_input.pressed(KeyCode::ArrowLeft) {
        movement -= *right; // Left relative to camera
    }
    if keyboard_input.pressed(KeyCode::KeyD) || keyboard_input.pressed(KeyCode::ArrowRight) {
        movement += *right; // Right relative to camera
    }

    // Keep movement horizontal (don't fly up/down)
    movement.y = 0.0;

    // Apply movement
    if movement != Vec3::ZERO {
        movement = movement.normalize() * speed * time.delta_seconds();
        player_transform.translation += movement;
    }
}

fn mouse_look(
    mut mouse_motion: EventReader<bevy::input::mouse::MouseMotion>,
    player_query: Query<&Transform, (With<Player>, Without<PlayerCamera>)>,
    mut camera_query: Query<&mut Transform, (With<PlayerCamera>, Without<Player>)>,
    mut windows: Query<&mut Window>,
) {
    let Ok(player_transform) = player_query.get_single() else {
        return;
    };
    let Ok(mut camera_transform) = camera_query.get_single_mut() else {
        return;
    };

    // Lock cursor to window center for FPS-style mouse look
    if let Ok(mut window) = windows.get_single_mut() {
        window.cursor.grab_mode = bevy::window::CursorGrabMode::Locked;
        window.cursor.visible = false;
    }

    let sensitivity = 0.002; // Mouse sensitivity
    let mut yaw = 0.0;
    let mut pitch = 0.0;

    // Process mouse motion
    for motion in mouse_motion.read() {
        yaw -= motion.delta.x * sensitivity;
        pitch -= motion.delta.y * sensitivity;
    }

    // Clamp pitch to prevent over-rotation
    let current_pitch = camera_transform.rotation.to_euler(EulerRot::YXZ).1;
    let max_pitch = 1.5; // About 86 degrees
    let new_pitch = (current_pitch + pitch).clamp(-max_pitch, max_pitch);
    pitch = new_pitch - current_pitch;

    // Apply rotation
    if yaw != 0.0 || pitch != 0.0 {
        camera_transform.rotate_y(yaw);
        camera_transform.rotate_local_x(pitch);
    }

    // Keep camera at player position
    camera_transform.translation = player_transform.translation + Vec3::new(0.0, 1.0, 0.0);
}

fn emit_sound_ping(
    mut commands: Commands,
    mut player_query: Query<(&Transform, &mut SoundEmitter), With<Player>>,
    time: Res<Time>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
) {
    let Ok((player_transform, mut sound_emitter)) = player_query.get_single_mut() else {
        return;
    };

    // Update automatic ping timer
    sound_emitter.timer.tick(time.delta());

    // Manual ping with spacebar or automatic ping
    let should_ping =
        keyboard_input.just_pressed(KeyCode::Space) || sound_emitter.timer.just_finished();

    if should_ping {
        println!(
            "🔊 Emitting sound ping from position: {:?}",
            player_transform.translation
        );

        // Emit sound waves in multiple directions
        let directions = [
            Vec3::new(1.0, 0.0, 0.0),               // Right
            Vec3::new(-1.0, 0.0, 0.0),              // Left
            Vec3::new(0.0, 0.0, 1.0),               // Forward
            Vec3::new(0.0, 0.0, -1.0),              // Backward
            Vec3::new(1.0, 0.0, 1.0).normalize(),   // Diagonal
            Vec3::new(-1.0, 0.0, 1.0).normalize(),  // Diagonal
            Vec3::new(1.0, 0.0, -1.0).normalize(),  // Diagonal
            Vec3::new(-1.0, 0.0, -1.0).normalize(), // Diagonal
        ];

        for direction in directions {
            commands.spawn(SoundWave {
                origin: player_transform.translation,
                direction,
                speed: 343.0, // Speed of sound in m/s
                max_distance: 50.0,
                traveled_distance: 0.0,
                bounces_remaining: 3,
            });
        }
    }
}

fn update_sound_reflections(
    mut commands: Commands,
    mut sound_wave_query: Query<(Entity, &mut SoundWave)>,
    collider_query: Query<(&Transform, &ReflectiveSurface), (With<Collider>, Without<SoundWave>)>,
    rapier_context: Res<RapierContext>,
    time: Res<Time>,
) {
    for (entity, mut sound_wave) in sound_wave_query.iter_mut() {
        let distance_this_frame = sound_wave.speed * time.delta_seconds();

        // Cast a ray to check for collisions
        let ray_start = sound_wave.origin + sound_wave.direction * sound_wave.traveled_distance;
        let ray_direction = sound_wave.direction;

        // Cast ray for the full remaining distance of the sound wave
        let ray_distance = (sound_wave.max_distance - sound_wave.traveled_distance)
            .min(distance_this_frame * 10.0);

        // Debug ray casting less frequently to avoid spam
        if sound_wave.traveled_distance < 1.0 {
            println!(
                "🔍 Ray cast from {:?} dir {:?} dist {:.1}m",
                ray_start, ray_direction, ray_distance
            );
        }

        if let Some((hit_entity, hit_distance)) = rapier_context.cast_ray(
            ray_start,
            ray_direction,
            ray_distance,
            true,
            QueryFilter::default(),
        ) {
            println!(
                "✅ RAY HIT! Entity: {:?}, Distance: {:.2}m",
                hit_entity, hit_distance
            );
            // Sound wave hit something!
            if let Ok((_hit_transform, reflective_surface)) = collider_query.get(hit_entity) {
                println!(
                    "🎯 Found reflective surface: {:?}",
                    reflective_surface.material_type
                );
                let hit_point = sound_wave.origin
                    + sound_wave.direction * (sound_wave.traveled_distance + hit_distance);
                let distance_to_player = hit_point.distance(sound_wave.origin);

                // Calculate return time (there and back)
                let return_time = (distance_to_player * 2.0) / sound_wave.speed;

                // Calculate audio properties for this material
                let frequency = match reflective_surface.material_type {
                    SurfaceMaterial::Metal => 1200.0, // High pitched metallic
                    SurfaceMaterial::Wood => 400.0,   // Mid-range woody
                    SurfaceMaterial::Stone => 800.0,  // Higher stone sound
                    SurfaceMaterial::Fabric => 200.0, // Low muffled sound
                };

                // Schedule audio feedback based on material and distance
                commands.spawn(AudioFeedback {
                    material: reflective_surface.material_type.clone(),
                    distance: distance_to_player,
                    timer: Timer::from_seconds(return_time, TimerMode::Once),
                    volume: calculate_volume(distance_to_player),
                    frequency,
                });

                println!(
                    "🔊 Sound reflected off {:?} at distance {:.1}m (return time: {:.2}s)",
                    reflective_surface.material_type, distance_to_player, return_time
                );

                // Immediately play audio feedback for debugging
                create_audio_feedback(
                    &reflective_surface.material_type,
                    frequency,
                    calculate_volume(distance_to_player),
                );
            }

            // Remove this sound wave as it has completed its journey
            commands.entity(entity).despawn();
        } else {
            // Update traveled distance
            sound_wave.traveled_distance += distance_this_frame;

            // Debug: Show sound wave progress occasionally
            if (sound_wave.traveled_distance / 5.0) as i32
                != ((sound_wave.traveled_distance - distance_this_frame) / 5.0) as i32
            {
                println!(
                    "🌊 Sound wave traveled {:.1}m/{:.1}m",
                    sound_wave.traveled_distance, sound_wave.max_distance
                );
            }

            // Remove sound wave if it has traveled too far
            if sound_wave.traveled_distance >= sound_wave.max_distance {
                println!(
                    "❌ Sound wave expired at {:.1}m",
                    sound_wave.traveled_distance
                );
                commands.entity(entity).despawn();
            }
        }
    }
}

fn calculate_volume(distance: f32) -> f32 {
    // Volume decreases with distance (inverse square law, but clamped for playability)
    let base_volume = 1.0;
    let min_volume = 0.1;
    let _max_distance = 20.0;

    let volume = base_volume * (1.0 / (1.0 + distance * 0.1));
    volume.max(min_volume).min(base_volume)
}

fn setup_audio(mut commands: Commands, asset_server: Res<AssetServer>) {
    // Try to load a simple beep sound, or create a placeholder
    let beep_handle = asset_server.load("sounds/beep.aiff");

    commands.insert_resource(SoundAssets {
        beep_sound: beep_handle,
    });
}

fn play_audio_feedback(
    mut commands: Commands,
    mut audio_feedback_query: Query<(Entity, &mut AudioFeedback)>,
    time: Res<Time>,
) {
    for (entity, mut feedback) in audio_feedback_query.iter_mut() {
        feedback.timer.tick(time.delta());

        if feedback.timer.just_finished() {
            let material_name = match feedback.material {
                SurfaceMaterial::Metal => "metal",
                SurfaceMaterial::Wood => "wood",
                SurfaceMaterial::Stone => "stone",
                SurfaceMaterial::Fabric => "fabric",
            };

            let distance_description = if feedback.distance < 2.0 {
                "very close"
            } else if feedback.distance < 5.0 {
                "close"
            } else if feedback.distance < 10.0 {
                "medium distance"
            } else {
                "far away"
            };

            // Create audio feedback
            create_audio_feedback(&feedback.material, feedback.frequency, feedback.volume);

            // Also log to console for debugging
            println!(
                "🎵 Echo: {} surface at {} ({:.1}m) - freq: {:.0}Hz, vol: {:.2}",
                material_name,
                distance_description,
                feedback.distance,
                feedback.frequency,
                feedback.volume
            );

            // Remove the feedback component as it has been processed
            commands.entity(entity).despawn();
        }
    }
}

fn create_audio_feedback(material: &SurfaceMaterial, frequency: f32, volume: f32) {
    // Create different audio feedback based on material
    let material_name = match material {
        SurfaceMaterial::Metal => "METAL",
        SurfaceMaterial::Wood => "WOOD",
        SurfaceMaterial::Stone => "STONE",
        SurfaceMaterial::Fabric => "FABRIC",
    };

    let duration = match material {
        SurfaceMaterial::Metal => 0.1,
        SurfaceMaterial::Wood => 0.15,
        SurfaceMaterial::Stone => 0.08,
        SurfaceMaterial::Fabric => 0.2,
    };

    // Visual feedback in console with audio cue
    let volume_bar = "█".repeat((volume * 10.0) as usize);
    let freq_display = format!("{:.0}Hz", frequency);

    println!(
        "🎵 {} ECHO! {} [{}] {:.2}s",
        material_name, freq_display, volume_bar, duration
    );

    // Create actual audio beep - simplified approach
    create_beep_sound(frequency, duration, volume);
}

fn create_beep_sound(frequency: f32, duration: f32, volume: f32) {
    // For now, just use enhanced visual feedback
    // We'll implement proper Bevy audio in the next step
    let pitch_desc = if frequency > 1000.0 {
        "HIGH PING!"
    } else if frequency > 600.0 {
        "MID TONE"
    } else {
        "LOW THUD"
    };

    let volume_stars = "*".repeat((volume * 20.0) as usize);
    println!(
        "🎵 {} [{}] {:.0}Hz {:.2}s",
        pitch_desc, volume_stars, frequency, duration
    );
}
